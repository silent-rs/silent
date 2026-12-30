use silent::prelude::{Level, Listener, Route, Server, logger};
use silent::{CertificateStore, Request};

#[tokio::main]
async fn main() {
    logger::fmt().with_max_level(Level::INFO).init();
    let route = Route::new("").get(|_req: Request| async { Ok("hello world") });

    let store = CertificateStore::builder()
        .cert_path("./examples/tls/certs/localhost+2.pem")
        .key_path("./examples/tls/certs/localhost+2-key.pem")
        .build()
        .expect("failed to load TLS certificate and private key");
    let listener: Listener = tokio::net::TcpListener::bind("127.0.0.1:8443")
        .await
        .expect("failed to bind")
        .into();

    // tls_with_cert 使用 HTTPS 默认的 h2 和 http/1.1 ALPN 配置。
    Server::new()
        .listen(listener.tls_with_cert(&store))
        .serve(route)
        .await;
}
