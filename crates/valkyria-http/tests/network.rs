use valkyria_http::{download, send_https};
use std::time::Duration;

#[test]
#[ignore = "uses the public Minecraft metadata service"]
fn pinned_metadata_and_asset_index_download_with_exact_size_limits() {
    for (name, hash, size) in [
        ("1.8.9", "d546f1707a3f2b7d034eece5ea2e311eda875787", 18244),
        ("1.8", "f6ad102bcaa53b1a58358f16e376d548d44933ec", 78494),
    ] {
        let url = format!("https://piston-meta.mojang.com/v1/packages/{hash}/{name}.json");
        let body = download(&url, Duration::from_secs(15), size).unwrap();
        assert_eq!(body.len() as u64, size);
        assert!(body.starts_with(b"{"));
    }
}

#[test]
#[ignore = "uses Microsoft public metadata without signing in"]
fn read_microsoft_sign_in_metadata() {
    let resp = send_https(
        "GET",
        "https://login.microsoftonline.com/consumers/v2.0/.well-known/openid-configuration",
        &[("Accept".into(), "application/json".into())],
        None,
        Duration::from_secs(15),
    )
    .unwrap();
    assert_eq!(resp.status, 200);
    assert!(String::from_utf8_lossy(&resp.body).contains("authorization_endpoint"));
}
