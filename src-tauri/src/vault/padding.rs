pub const MIN_BUCKET: usize = 4 * 1024;
pub const BUCKET_CAP: usize = 1024 * 1024;
pub const CHUNK_BUCKET: usize = 1024 * 1024;

pub fn padded_len(len: usize) -> Option<usize> {
    if len <= MIN_BUCKET {
        Some(MIN_BUCKET)
    } else if len <= BUCKET_CAP {
        len.checked_next_power_of_two()
    } else {
        len.div_ceil(CHUNK_BUCKET).checked_mul(CHUNK_BUCKET)
    }
}

pub fn is_bucket(len: usize) -> bool {
    padded_len(len) == Some(len)
}
