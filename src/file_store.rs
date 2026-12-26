use actix_web::{
    error::{ErrorBadRequest, ErrorUnauthorized},
    web, HttpMessage, HttpRequest, HttpResponse,
};
use aws_config::{meta::region::RegionProviderChain, BehaviorVersion};
use aws_sdk_s3::{
    config::{
        timeout::TimeoutConfig, Region, RequestChecksumCalculation, ResponseChecksumValidation,
    },
    primitives::ByteStream,
    Client,
};
use serde_json::Value;
use std::{env, io, time::Duration};

pub struct S3Store {
    client: Client,
    bucket: String,
    prefix: String,
}

struct Settings {
    bucket: String,
    prefix: String,
    endpoint: Option<String>,
    region: Option<String>,
    force_path_style: bool,
}

impl Settings {
    fn load(get: impl Fn(&str) -> Option<String>) -> io::Result<Self> {
        let bucket = get("S3_BUCKET")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "S3_BUCKET is required"))?;
        let force_path_style = match get("S3_FORCE_PATH_STYLE").as_deref() {
            None | Some("true") => true,
            Some("false") => false,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "S3_FORCE_PATH_STYLE must be true or false",
                ))
            }
        };
        Ok(Self {
            bucket,
            prefix: get("S3_PREFIX").unwrap_or_else(|| "electerm/".into()),
            endpoint: get("S3_ENDPOINT").filter(|value| !value.is_empty()),
            region: get("S3_REGION").filter(|value| !value.is_empty()),
            force_path_style,
        })
    }
}

impl S3Store {
    pub fn new(client: Client, bucket: String, prefix: String) -> Self {
        Self {
            client,
            bucket,
            prefix: prefix.trim_matches('/').to_string(),
        }
    }

    pub async fn from_env() -> io::Result<Self> {
        let settings = Settings::load(|key| env::var(key).ok())?;
        let region = RegionProviderChain::first_try(settings.region.map(Region::new))
            .or_default_provider()
            .or_else(Region::new("us-east-1"));
        let shared = aws_config::defaults(BehaviorVersion::latest())
            .region(region)
            .timeout_config(
                TimeoutConfig::builder()
                    .operation_timeout(Duration::from_secs(30))
                    .operation_attempt_timeout(Duration::from_secs(10))
                    .build(),
            )
            .load()
            .await;
        let mut config = aws_sdk_s3::config::Builder::from(&shared)
            .force_path_style(settings.force_path_style)
            // Avoid optional checksum/trailer requirements on S3-compatible servers.
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .response_checksum_validation(ResponseChecksumValidation::WhenRequired);
        if let Some(endpoint) = settings.endpoint {
            config = config.endpoint_url(endpoint);
        }
        Ok(Self::new(
            Client::from_conf(config.build()),
            settings.bucket,
            settings.prefix,
        ))
    }

    fn key(&self, user_id: &str) -> String {
        if self.prefix.is_empty() {
            format!("{user_id}.json")
        } else {
            format!("{}/{user_id}.json", self.prefix)
        }
    }
}

fn sanitize_user_id(user_id: &str) -> Result<(), &'static str> {
    if user_id.is_empty() || user_id.len() > 100 {
        return Err("Invalid user_id length");
    }
    if !user_id
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Invalid user_id characters");
    }
    Ok(())
}

fn user_id(req: &HttpRequest) -> Result<String, actix_web::Error> {
    let id = req
        .extensions()
        .get::<String>()
        .cloned()
        .ok_or_else(|| ErrorUnauthorized("User ID not found"))?;
    sanitize_user_id(&id).map_err(|error| ErrorBadRequest(format!("Invalid user ID: {error}")))?;
    Ok(id)
}

pub async fn write(
    req: HttpRequest,
    json_data: web::Json<Value>,
    store: web::Data<S3Store>,
) -> HttpResponse {
    let id = match user_id(&req) {
        Ok(id) => id,
        Err(error) => return error.error_response(),
    };
    let body = json_data.into_inner().to_string().into_bytes();
    match store
        .client
        .put_object()
        .bucket(&store.bucket)
        .key(store.key(&id))
        .content_type("application/json")
        .body(ByteStream::from(body))
        .send()
        .await
    {
        Ok(_) => HttpResponse::Ok().body("ok"),
        Err(error) => {
            log::error!("S3 PutObject failed: {error:?}");
            HttpResponse::InternalServerError().body("Unable to write data")
        }
    }
}

pub async fn read(req: HttpRequest, store: web::Data<S3Store>) -> HttpResponse {
    let id = match user_id(&req) {
        Ok(id) => id,
        Err(error) => return error.error_response(),
    };
    let object = match store
        .client
        .get_object()
        .bucket(&store.bucket)
        .key(store.key(&id))
        .send()
        .await
    {
        Ok(object) => object,
        Err(error)
            if error
                .as_service_error()
                .is_some_and(|error| error.is_no_such_key()) =>
        {
            return HttpResponse::NotFound().body("Data not found");
        }
        Err(error) => {
            log::error!("S3 GetObject failed: {error:?}");
            return HttpResponse::InternalServerError().body("Unable to read data");
        }
    };
    let bytes = match object.body.collect().await {
        Ok(bytes) => bytes.into_bytes(),
        Err(error) => {
            log::error!("S3 response body failed: {error:?}");
            return HttpResponse::InternalServerError().body("Unable to read data");
        }
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(value) => HttpResponse::Ok().json(value),
        Err(error) => {
            log::error!("Invalid JSON in S3 object: {error}");
            HttpResponse::InternalServerError().body("Unable to parse stored data")
        }
    }
}

pub async fn test(req: HttpRequest) -> HttpResponse {
    match req.extensions().get::<String>() {
        Some(id) => HttpResponse::Ok().body(id.clone()),
        None => HttpResponse::Unauthorized().body("User ID not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_user_ids() {
        for id in ["valid_user123", "user-name", "User_123-test", "用户"] {
            assert!(sanitize_user_id(id).is_ok());
        }
        for id in [
            "",
            "../etc/passwd",
            "..",
            "user/admin",
            "user\\admin",
            "user@example.com",
            "user name",
            "user$name",
            "user;name",
            &"a".repeat(101),
        ] {
            assert!(sanitize_user_id(id).is_err(), "accepted {id}");
        }
    }

    #[test]
    fn validates_settings() {
        assert!(Settings::load(|_| None).is_err());
        assert!(Settings::load(|_| Some(" ".into())).is_err());
        let defaults = Settings::load(|key| (key == "S3_BUCKET").then(|| "sync".into())).unwrap();
        assert!(defaults.force_path_style);
        assert_eq!(defaults.prefix, "electerm/");
        assert!(defaults.endpoint.is_none());
        assert!(Settings::load(|key| Some(
            if key == "S3_FORCE_PATH_STYLE" {
                "yes"
            } else {
                "sync"
            }
            .into()
        ))
        .is_err());
        let virtual_host = Settings::load(|key| match key {
            "S3_BUCKET" => Some("sync".into()),
            "S3_FORCE_PATH_STYLE" => Some("false".into()),
            _ => None,
        })
        .unwrap();
        assert!(!virtual_host.force_path_style);
    }
}
