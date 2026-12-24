use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

tokio::task_local!(pub static REQUEST_ID:String);
pub fn request_id() -> String {
    REQUEST_ID.try_with(Clone::clone).unwrap_or_default()
}
pub type Result<T> = std::result::Result<T, ApiError>;
#[derive(Debug, Clone, Copy)]
pub struct ApiError(pub StatusCode, pub &'static str, pub &'static str);
pub const INTERNAL: ApiError = ApiError(
    StatusCode::INTERNAL_SERVER_ERROR,
    "INTERNAL",
    "操作失败，请稍后重试",
);
pub const LOGIN: ApiError = ApiError(StatusCode::UNAUTHORIZED, "UNAUTHENTICATED", "请重新登录");
pub const DENIED: ApiError = ApiError(StatusCode::FORBIDDEN, "FORBIDDEN", "没有权限执行此操作");
pub const INVALID: ApiError = ApiError(
    StatusCode::UNPROCESSABLE_ENTITY,
    "INVALID_INPUT",
    "请检查输入内容",
);
pub const MISSING: ApiError = ApiError(StatusCode::NOT_FOUND, "NOT_FOUND", "接口或记录不存在");
pub const CONFLICT: ApiError =
    ApiError(StatusCode::CONFLICT, "CONFLICT", "数据已变更，请刷新后重试");
pub const BUSY: ApiError = ApiError(
    StatusCode::SERVICE_UNAVAILABLE,
    "UNAVAILABLE",
    "服务繁忙，请稍后重试",
);
impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        if matches!(e, sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed) {
            return BUSY;
        }
        if let Some(db) = e.as_database_error() {
            if db.is_unique_violation() {
                return CONFLICT;
            }
            if db
                .code()
                .and_then(|s| s.parse::<u32>().ok())
                .is_some_and(|c| matches!(c & 255, 5 | 6))
            {
                return BUSY;
            }
        }
        tracing::error!(request_id=%request_id(),error=%e,"database");
        INTERNAL
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let field = match self.1 {
            "PASSWORD_LENGTH" => Some("password"),
            "WRONG_PASSWORD" => Some("current_password"),
            _ => None,
        };
        let details = field.map_or_else(|| json!({}), |name| json!({"field":name}));
        let mut r=(self.0,Json(json!({"request_id":request_id(),"error":{"code":self.1,"message":self.2,"details":details}}))).into_response();
        r.extensions_mut().insert(self);
        if self.0 == StatusCode::SERVICE_UNAVAILABLE {
            r.headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("3"));
        }
        r
    }
}
pub fn data(value: Value) -> Response {
    Json(json!({"request_id":request_id(),"data":value})).into_response()
}
