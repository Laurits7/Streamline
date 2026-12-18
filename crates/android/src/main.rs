// On Android the app starts from the library (`run`, the mobile entry point); this binary
// runs the same app on a desktop for development.
fn main() {
    streamline_android::run()
}
