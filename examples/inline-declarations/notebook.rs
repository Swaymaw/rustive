fn main() {
    // %% Define config
    use std::path::PathBuf;

    struct Config {
        path: PathBuf,
    }

    impl Config {
        fn label(&self) -> String {
            format!("output: {}", self.path.display())
        }
    }

    // %% Create config
    let config = Config {
        path: PathBuf::from("results"),
    };

    // %% Display config
    println!("{}", config.label());
}
