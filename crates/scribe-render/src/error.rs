use std::error::Error;

#[derive(Debug, thiserror::Error)]
pub enum PaintError {
    #[error("the window did not accept an image")]
    ImageRejected(#[source] Box<dyn Error + Send + Sync>),
    #[error("a picture of {width}×{height} pixels came with {bytes} bytes")]
    DamagedPicture {
        width: u32,
        height: u32,
        bytes: usize,
    },
}
