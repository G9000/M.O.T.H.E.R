#[cfg(windows)]
mod fixture;

fn main() {
    #[cfg(windows)]
    fixture::run();
}
