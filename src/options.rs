pub const MAX_FILES: usize = 100;

#[derive(PartialEq, Debug, Clone, Default)]
pub struct ShowParams {
    pub files: Vec<String>,
    pub index: usize,
}

#[derive(PartialEq, Debug, Clone, Default)]
pub struct DataFile {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(PartialEq, Debug, Clone, Default)]
pub struct ShowDataParams {
    pub files: Vec<DataFile>,
    pub index: usize,
}
