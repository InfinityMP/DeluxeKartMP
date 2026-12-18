// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 anarqz and contributors. Part of DeluxeKartMP: https://github.com/InfinityMP/DeluxeKartMP
// Free software under the GNU AGPL v3 or later (LICENSE). Built on NobodyPlaysLonelyNow by anarqz,
// https://github.com/InfinityMP/NobodyPlaysLonelyNow (its additional terms: npln/ADDITIONAL-TERMS.md).
//! The DeluxeKartMP server, `server` (`server.exe` on Windows): the shared NPLN server program (`npln/rust/server`,
//! which says what its commands are) as DeluxeKartMP, with every player's VR in `vr.db` beside its `server.toml`
//! (or `DELUXEKARTMP_VR_DB`).

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    npln_server::run_nex(deluxekartmp_rules::PRODUCT, deluxekartmp_rules::game(&args)).await
}
