use verification_contracts::OwnedByte;

#[test]
fn owner_survives_moves_and_is_released_once() {
    let owner = OwnedByte::new(42);
    let moved = owner;
    assert_eq!(moved.get(), 42);
    drop(moved);
}

#[test]
fn independent_owners_do_not_alias() {
    let a = OwnedByte::new(7);
    let b = OwnedByte::new(9);
    drop(a);
    assert_eq!(b.get(), 9);
}
