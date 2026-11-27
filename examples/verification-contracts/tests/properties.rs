use proptest::prelude::*;
use verification_contracts::checked_total;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn checked_sum_matches_wider_integer_oracle(values in proptest::collection::vec(any::<u32>(), 0..65)) {
        // Wider arithmetic is an independent oracle: at most 64 u32 values
        // cannot overflow u64; production uses checked u32 accumulation.
        let oracle: u64 = values.iter().map(|&value| u64::from(value)).sum();
        prop_assert_eq!(checked_total(&values), u32::try_from(oracle).ok());
    }
}

#[test]
fn explicit_boundary_vectors() {
    assert_eq!(checked_total(&[]), Some(0));
    assert_eq!(checked_total(&[u32::MAX, 0]), Some(u32::MAX));
    assert_eq!(checked_total(&[u32::MAX, 1]), None);
}
