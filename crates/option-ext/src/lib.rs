pub trait OptionExt<T> {
    fn contains<U>(&self, expected: &U) -> bool
    where
        U: PartialEq<T>;
}

impl<T> OptionExt<T> for Option<T> {
    fn contains<U>(&self, expected: &U) -> bool
    where
        U: PartialEq<T>,
    {
        self.as_ref().is_some_and(|value| expected == value)
    }
}

#[cfg(test)]
mod tests {
    use super::OptionExt;

    #[test]
    fn only_a_value_that_is_there_can_match() {
        assert!(OptionExt::contains(&Some(3), &3));
        assert!(!OptionExt::contains(&Some(3), &4));
        assert!(!OptionExt::contains(&None::<i32>, &3));
    }
}
