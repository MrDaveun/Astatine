mod data;
mod interface;

fn main() {
    if let Err(err) = interface::window::run() {
        eprintln!("astatine: {err}");
        std::process::exit(1);
    }
}
