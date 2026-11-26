#[derive(alkahest::Formula)]
#[alkahest(version = 2, forward_compatible(0..=3))]
struct Message {
    id: u32,
    #[alkahest(added in 1)]
    flags: u8,
    #[alkahest(added in 2)]
    counter: u16,
}
