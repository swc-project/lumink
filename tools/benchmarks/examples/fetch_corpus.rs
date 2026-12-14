//! Populate the input cache explicitly. Benchmarks never access the network.

#[path = "../corpus.rs"]
mod corpus;

use std::{
    fs,
    process::{Command, Output},
};

fn download(url: &str) -> Output {
    Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--retry",
            "2",
            "--connect-timeout",
            "10",
            "--max-time",
            "60",
            "--header",
            "Accept: application/vnd.github.raw+json",
        ])
        .arg(url)
        .output()
        .expect("curl is required to download benchmark inputs")
}

fn main() {
    for sample in corpus::samples() {
        let cache = sample.cache_path();
        if cache.exists() {
            sample.read();
            continue;
        }

        let corpus::Sample {
            upstream,
            revision,
            path,
            ..
        } = sample;
        let url = format!("https://raw.githubusercontent.com/{upstream}/{revision}/{path}");
        println!("Fetching {} {} from {url}", sample.language, sample.size);
        let mut response = download(&url);
        if !response.status.success() {
            response = download(&format!(
                "https://api.github.com/repos/{upstream}/contents/{path}?ref={revision}"
            ));
        }
        assert!(
            response.status.success(),
            "cannot download {url} ({})",
            String::from_utf8_lossy(&response.stderr)
        );
        sample.verify(std::str::from_utf8(&response.stdout).unwrap());
        fs::create_dir_all(cache.parent().unwrap()).unwrap();
        fs::write(cache, response.stdout).unwrap();
    }
}
