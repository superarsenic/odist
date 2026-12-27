use super::package::ExtensionProblem;
use odist_core::style::{BlockType, BoxStyleRef, is_name_part};
use serde_json::{Map, Value};
use std::collections::HashSet;

const BLOCKS: &str = "blocks";
const MOST_BLOCKS: usize = 100;

pub(super) fn blocks_of(
    manifest: &Map<String, Value>,
    extension: &str,
) -> Result<Vec<BlockType>, ExtensionProblem> {
    let Some(blocks) = manifest.get(BLOCKS) else {
        return Ok(Vec::new());
    };
    let blocks = blocks.as_array().filter(|list| list.len() <= MOST_BLOCKS);
    let blocks = blocks.and_then(|list| {
        let blocks = list.iter().map(|block| block_type(block, extension));
        blocks.collect::<Option<Vec<_>>>()
    });
    let mut seen = HashSet::new();
    blocks
        .filter(|blocks| blocks.iter().all(|block| seen.insert(block.id.clone())))
        .ok_or(ExtensionProblem::Damaged(BLOCKS))
}

fn block_type(block: &Value, extension: &str) -> Option<BlockType> {
    let name = block["type"].as_str().filter(|name| is_name_part(name))?;
    let block = BlockType::from_json(format!("{extension}/{name}").into(), block)?;
    let is_known = |style: BoxStyleRef| BoxStyleRef::BUILT_IN.contains(&style);
    block.box_style.is_none_or(is_known).then_some(block)
}
