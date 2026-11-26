pub mod api;
pub mod crosscheck;
pub mod db;
pub mod domain;
pub mod ingestion;
pub mod state;

// Kept as a trivial library surface marker for now.
pub fn placeholder() -> u8 {
    1
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_works() {
        assert_eq!(super::placeholder(), 1);
    }
}
