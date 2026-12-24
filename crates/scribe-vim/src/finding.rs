use crate::command::Find;

pub fn find_in(
    text: &[char],
    from: usize,
    find: Find,
    count: u32,
    repeating: bool,
) -> Option<usize> {
    let skipped = usize::from(find.till && repeating);
    let further = usize::try_from(count).ok()?.saturating_sub(1);
    let places = text
        .iter()
        .enumerate()
        .filter(|(_, character)| **character == find.character)
        .map(|(at, _)| at);
    let shift = usize::from(find.till);
    if find.direction.is_forward() {
        let first = from + 1 + skipped;
        places
            .filter(|at| *at >= first)
            .nth(further)
            .map(|at| at - shift)
    } else {
        let end = from.saturating_sub(skipped);
        let before: Vec<usize> = places.take_while(|at| *at < end).collect();
        before.iter().rev().nth(further).map(|at| at + shift)
    }
}
