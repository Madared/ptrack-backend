pub fn placeholder() -> u8 { 1 }

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_works() {
        assert_eq!(super::placeholder(), 1);
    }
}
