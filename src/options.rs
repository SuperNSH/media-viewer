pub const MAX_FILES: usize = 100;

#[derive(PartialEq, Debug, Clone, Default)]
pub struct ShowParams {
    pub files: Vec<String>,
    pub index: usize,
}
