use crate::StoreError;
use crate::loading::{StoredId, json};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use scribe_core::encoding::{operations_from, operations_value};
use scribe_core::{EventRef, Id, LogEntry, Origin};
use serde_json::Value;
use std::sync::Arc;

const ORIGINS: [(Origin, &str); 6] = [
    (Origin::User, "user"),
    (Origin::Undo, "undo"),
    (Origin::Redo, "redo"),
    (Origin::Vim, "vim"),
    (Origin::Import, "import"),
    (Origin::Remote, "remote"),
];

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

pub(crate) fn append(
    transaction: &Transaction,
    document: Id,
    entries: &[LogEntry],
) -> Result<(), StoreError> {
    let Some(newest) = entries.last() else {
        return Ok(());
    };
    let mut write = transaction.prepare_cached(
        "INSERT INTO log (doc_id, agent, seq, seq_len, transaction_id, author, parents, origin, \
         timestamp_ms, operations) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
    let mut query = connection.prepare(
        "SELECT agent, seq, transaction_id, author, parents, origin, timestamp_ms, operations \
         FROM log WHERE doc_id = ? ORDER BY ord",
    )?;
    let mut rows = query.query([document.to_bytes()])?;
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
    Ok(LogEntry {
        event: EventRef {
            agent: row.get::<_, StoredId>(0)?.0,
            sequence: read_number(row.get(1)?)?,
        },
        parents,
        transaction: Arc::new(scribe_core::Transaction {
            id: row.get::<_, StoredId>(2)?.0,
            author: row.get::<_, StoredId>(3)?.0,
            origin,
            timestamp_ms: row.get(6)?,
            ..scribe_core::Transaction::new(operations)
        }),
    })
}
