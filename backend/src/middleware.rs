use crate::{error::*, state::App};
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::net::SocketAddr;

pub fn single<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    let entries = headers.get_all(key);
    let mut values = entries.iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

#[derive(Clone)]
pub struct LanEnabled;

#[derive(Clone)]
pub struct LanHost(pub String);

pub fn authority(ip: std::net::Ipv4Addr, port: u16) -> String {
    if port == 80 {
        ip.to_string()
    } else {
        format!("{ip}:{port}")
    }
}

pub async fn guard(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let Ok(id) = crate::auth::random() else {
        return INTERNAL.into_response();
    };
    REQUEST_ID.scope(id,async move {
        let started=std::time::Instant::now();
        let headers=req.headers();
        let host=single(headers,"host").unwrap_or_default();
        let write=!matches!(*req.method(),Method::GET|Method::HEAD);
        // The LAN marker is attached only to the selected adapter's listener.
        let allowed = if let Some(lan) = req.extensions().get::<LanHost>() {
            host == lan.0 && matches!(peer, SocketAddr::V4(addr) if addr.ip().is_private())
                && req.uri().path() != "/api/v1/setup"
        } else {
            peer.ip().is_loopback() && (host == app.host || (app.dev && host == "127.0.0.1:5173"))
        };
        let origin=format!("http://{host}");
        let valid=allowed && (!write || single(headers,"origin")==Some(origin.as_str()));
        let api=req.uri().path().starts_with("/api/");
        let mut res=if !valid {DENIED.into_response()} else {
            next.run(req).await
        };
        if api && res.status().is_client_error() && !res.headers().get(header::CONTENT_TYPE)
            .is_some_and(|v|v.as_bytes().starts_with(b"application/json")){
            let status=res.status();
            let allow=res.headers().get(header::ALLOW).cloned();
            res=if status==StatusCode::METHOD_NOT_ALLOWED {
                ApiError(status,"METHOD_NOT_ALLOWED","请求方法不支持").into_response()
            }else{ApiError(status,"BAD_REQUEST","请求参数无效").into_response()};
            if let Some(value)=allow{res.headers_mut().insert(header::ALLOW,value);}
        }
        let code=res.extensions().get::<ApiError>().map_or("",|e|e.1);
        tracing::info!(request_id=%request_id(),status=res.status().as_u16(),code,elapsed_ms=started.elapsed().as_millis() as u64,"http");
        res
    }).await
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = single(headers, header::COOKIE.as_str())?
        .split(';')
        .filter_map(|item| {
            let (key, value) = item.trim().split_once('=')?;
            (key == name).then_some(value)
        });
    let value = values.next()?;
    (values.next().is_none() && value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(value)
}
