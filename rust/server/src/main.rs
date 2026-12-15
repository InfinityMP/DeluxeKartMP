//! The DeluxeKartMP server, `server` (`server.exe` on Windows): the shared NPLN server program (`npln/rust/server`,
//! which says what its commands are) as DeluxeKartMP, with every player's VR in `vr.db` beside its `server.toml`
//! (or `DELUXEKARTMP_VR_DB`).

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    npln_server::run_nex(deluxekartmp_rules::PRODUCT, deluxekartmp_rules::game(&args)).await
}
