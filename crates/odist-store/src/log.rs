use crate::StoreError;
use crate::loading::{StoredId, json};
use crate::schema::ADD_STEPS;
use odist_core::encoding::{operations_from, operations_value};
use odist_core::{EventRef, Id, LogEntry, Origin, Position, Selection, UndoStep};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde_json::{Value, json as value};
use std::sync::Arc;

const ORIGINS: [(Origin, &str); 6] = [
    (Origin::User, "user"),
    (Origin::Undo, "undo"),
    (Origin::Redo, "redo"),
    (Origin::Vim, "vim"),
    (Origin::Import, "import"),
    (Origin::Remote, "remote"),
];

pub(crate) const KEPT_STEPS: i64 = 50;
const LONGEST_LOG: i64 = 2000;
const STARTS: &str = "starts";
const CONTINUES: &str = "continues";
const NO_OPERATIONS: &str = "[]";

fn unreadable() -> StoreError {
    StoreError::Unreadable("the log of changes".to_owned())
}

fn stored(number: u64) -> Result<i64, StoreError> {
    i64::try_from(number).map_err(|_| unreadable())
}

fn read_number(number: i64) -> Result<u64, StoreError> {
    u64::try_from(number).map_err(|_| unreadable())
}

fn origin_name(origin: Origin) -> &'static str {
    let known = ORIGINS.iter().find(|(known, _)| *known == origin);
    known.map_or("", |(_, name)| name)
}

fn origin_from(name: &str) -> Option<Origin> {
    let known = ORIGINS.iter().find(|(_, known)| *known == name);
    known.map(|(origin, _)| *origin)
}

fn parents_value(parents: &[EventRef]) -> Value {
    let parents = parents.iter();
    parents
        .map(|parent| format!("{}:{}", parent.agent, parent.sequence))
        .collect()
}

fn parents_from(value: &Value) -> Option<Vec<EventRef>> {
    let read = |parent: &Value| {
        let (agent, sequence) = parent.as_str()?.split_once(':')?;
        Some(EventRef {
            agent: Id::parse(agent)?,
            sequence: sequence.parse().ok()?,
        })
    };
    value.as_array()?.iter().map(read).collect()
}

fn step_name(step: UndoStep) -> &'static str {
    match step {
        UndoStep::Starts => STARTS,
        UndoStep::Continues => CONTINUES,
    }
}

fn step_from(name: &str) -> Option<UndoStep> {
    let known = [UndoStep::Starts, UndoStep::Continues];
    known.into_iter().find(|step| step_name(*step) == name)
}

fn selections_value(change: &odist_core::Transaction) -> Value {
    let place = |at: Position| value!([at.node.to_string(), at.offset.0]);
    let written = |selection: Option<Selection>| {
        selection.map(|selection| value!([place(selection.anchor), place(selection.caret)]))
    };
    value!([
        written(change.selection_before),
        written(change.selection_after)
    ])
}

fn selection_from(value: &Value) -> Option<Selection> {
    let place = |value: &Value| {
        let node = Id::parse(value[0].as_str()?)?;
        let offset = value[1].as_u64()?.try_into().ok()?;
        Some(Position::new(node, offset))
    };
    Some(Selection {
        anchor: place(&value[0])?,
        caret: place(&value[1])?,
    })
}

fn knows_steps(connection: &Connection) -> Result<bool, StoreError> {
    let query = "SELECT count(*) FROM pragma_table_info('log') WHERE name = 'step'";
    let found: i64 = connection.query_row(query, [], |row| row.get(0))?;
    Ok(found > 0)
}

fn first_recent(connection: &Connection, document: Id) -> Result<i64, StoreError> {
    let id = document.to_bytes();
    let query = "SELECT coalesce(max(ord), 0) + 1 FROM log WHERE doc_id = ? AND step IS NULL";
    let known: i64 = connection.query_row(query, [id], |row| row.get(0))?;
    let query = "SELECT ord FROM log WHERE doc_id = ? AND ord >= ? AND step = ? \
        ORDER BY ord DESC LIMIT 1 OFFSET ?";
    let bounds = params![id, known, STARTS, KEPT_STEPS - 1];
    let first = connection.query_row(query, bounds, |row| row.get(0));
    Ok(first.optional()?.unwrap_or(known))
}

pub(crate) fn recent(connection: &Connection, document: Id) -> Result<Vec<LogEntry>, StoreError> {
    if !knows_steps(connection)? {
        return Ok(Vec::new());
    }
    read_from(connection, document, first_recent(connection, document)?)
}

pub(crate) fn is_too_long(connection: &Connection, document: Id) -> Result<bool, StoreError> {
    let query = "SELECT log_length FROM documents WHERE doc_id = ?";
    let length: i64 = connection.query_row(query, [document.to_bytes()], |row| row.get(0))?;
    Ok(length > LONGEST_LOG)
}

pub(crate) fn holds_old_changes(connection: &Connection, document: Id) -> Result<bool, StoreError> {
    if !knows_steps(connection)? {
        return Ok(false);
    }
    let first = first_recent(connection, document)?;
    let query = "SELECT EXISTS (SELECT 1 FROM log WHERE doc_id = ? AND ord < ? \
        AND operations <> ?)";
    let bounds = params![document.to_bytes(), first, NO_OPERATIONS];
    Ok(connection.query_row(query, bounds, |row| row.get(0))?)
}

pub(crate) fn forget_old_changes(
    transaction: &Transaction,
    document: Id,
) -> Result<(), StoreError> {
    let id = document.to_bytes();
    let first = first_recent(transaction, document)?;
    transaction.execute(
        "DELETE FROM log WHERE doc_id = ? AND ord < ? \
         AND ord NOT IN (SELECT max(ord) FROM log GROUP BY agent)",
        params![id, first],
    )?;
    transaction.execute(
        "UPDATE log SET operations = ?, step = NULL, selections = NULL \
         WHERE doc_id = ? AND ord < ?",
        params![NO_OPERATIONS, id, first],
    )?;
    let query = "UPDATE documents SET log_length = \
        (SELECT count(*) FROM log WHERE doc_id = ?1) WHERE doc_id = ?1";
    transaction.execute(query, [id])?;
    Ok(())
}

pub(crate) fn append(
    transaction: &Transaction,
    document: Id,
    entries: &[LogEntry],
) -> Result<(), StoreError> {
    let Some(newest) = entries.last() else {
        return Ok(());
    };
    if !knows_steps(transaction)? {
        transaction.execute_batch(ADD_STEPS)?;
    }
    let mut write = transaction.prepare_cached(
        "INSERT INTO log (doc_id, agent, seq, seq_len, transaction_id, author, parents, origin, \
         timestamp_ms, operations, step, selections) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )?;
    for entry in entries {
        let change = &entry.transaction;
        write.execute(params![
            document.to_bytes(),
            entry.event.agent.to_bytes(),
            stored(entry.event.sequence)?,
            stored(change.sequence_length())?,
            change.id.to_bytes(),
            change.author.to_bytes(),
            parents_value(&entry.parents).to_string(),
            origin_name(change.origin),
            change.timestamp_ms,
            operations_value(&change.operations).to_string(),
            entry.step.map(step_name),
            selections_value(change).to_string(),
        ])?;
    }
    let query = "UPDATE documents SET log_length = log_length + ?, log_agent = ?, log_seq = ? \
        WHERE doc_id = ?";
    transaction.prepare_cached(query)?.execute(params![
        stored(entries.len() as u64)?,
        newest.event.agent.to_bytes(),
        stored(newest.event.sequence)?,
        document.to_bytes(),
    ])?;
    Ok(())
}

fn length_and_newest(row: &Row) -> rusqlite::Result<(i64, Option<(Id, i64)>)> {
    let agent: Option<StoredId> = row.get(1)?;
    let sequence: Option<i64> = row.get(2)?;
    let newest = agent.zip(sequence).map(|(agent, at)| (agent.0, at));
    Ok((row.get(0)?, newest))
}

pub(crate) fn head(connection: &Connection, document: Id) -> Result<Option<EventRef>, StoreError> {
    let id = document.to_bytes();
    let query = "SELECT log_length, log_agent, log_seq FROM documents WHERE doc_id = ?";
    let expected = connection.query_row(query, [id], length_and_newest)?;
    let query = "SELECT (SELECT count(*) FROM log NOT INDEXED WHERE doc_id = ?1), agent, seq \
        FROM log WHERE doc_id = ?1 ORDER BY ord DESC LIMIT 1";
    let found = connection.query_row(query, [id], length_and_newest);
    if found.optional()?.unwrap_or_default() != expected {
        let problem = "its text and its log of changes do not belong together";
        return Err(StoreError::Unreadable(problem.to_owned()));
    }
    let event = |(agent, sequence)| {
        let sequence = read_number(sequence)?;
        Ok(EventRef { agent, sequence })
    };
    expected.1.map(event).transpose()
}

pub(crate) fn next_sequence(connection: &Connection, agent: Id) -> Result<u64, StoreError> {
    let query = "SELECT seq + seq_len FROM log WHERE agent = ? ORDER BY seq DESC LIMIT 1";
    let next = connection.query_row(query, [agent.to_bytes()], |row| row.get(0));
    read_number(next.optional()?.unwrap_or_default())
}

pub(crate) fn read(connection: &Connection, document: Id) -> Result<Vec<LogEntry>, StoreError> {
    read_from(connection, document, 0)
}

fn read_from(
    connection: &Connection,
    document: Id,
    first: i64,
) -> Result<Vec<LogEntry>, StoreError> {
    let steps = if knows_steps(connection)? {
        "step, selections"
    } else {
        "NULL, NULL"
    };
    let mut query = connection.prepare(&format!(
        "SELECT agent, seq, transaction_id, author, parents, origin, timestamp_ms, operations, \
         {steps} FROM log WHERE doc_id = ? AND ord >= ? ORDER BY ord"
    ))?;
    let mut rows = query.query(params![document.to_bytes(), first])?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next()? {
        entries.push(entry_from(row)?);
    }
    Ok(entries)
}

fn entry_from(row: &Row) -> Result<LogEntry, StoreError> {
    let parents = parents_from(&json(row, 4)?).ok_or_else(unreadable)?;
    let origin = origin_from(&row.get::<_, String>(5)?).ok_or_else(unreadable)?;
    let operations = operations_from(json(row, 7)?)?;
    let step: Option<String> = row.get(8)?;
    let selections: Option<String> = row.get(9)?;
    let selections: Value = selections
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    Ok(LogEntry {
        event: EventRef {
            agent: row.get::<_, StoredId>(0)?.0,
            sequence: read_number(row.get(1)?)?,
        },
        parents,
        transaction: Arc::new(odist_core::Transaction {
            id: row.get::<_, StoredId>(2)?.0,
            author: row.get::<_, StoredId>(3)?.0,
            origin,
            timestamp_ms: row.get(6)?,
            selection_before: selection_from(&selections[0]),
            selection_after: selection_from(&selections[1]),
            ..odist_core::Transaction::new(operations)
        }),
        step: step.as_deref().and_then(step_from),
    })
}
