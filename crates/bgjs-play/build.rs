//! Stamps the build with its commit and gives the main thread benilla's stack size on Windows.

fn main() {
    benilla_buildstamp::emit();
}
