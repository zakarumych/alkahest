#[derive(alkahest::Formula)]
#[alkahest(version = 1, forward_compatible(0..=3))]
struct Message {
    id: u32,
    #[alkahest(added in 1)]
    flags: u8,
}
