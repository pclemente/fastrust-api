//! Typed, bounded multipart uploads. Use axum's streaming Multipart directly
//! when a file should be processed without buffering it in memory.
use super::*;
use axum::extract::Multipart;
use std::collections::BTreeMap;

/// Describes a file field on a multipart form.
#[derive(Debug, Clone, Copy)]
pub struct FileField {
    pub name: &'static str,
    pub required: bool,
    pub repeated: bool,
}

impl FileField {
    /// A required single file.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            required: true,
            repeated: false,
        }
    }
    pub const fn optional(mut self) -> Self {
        self.required = false;
        self
    }
    pub const fn repeated(mut self) -> Self {
        self.repeated = true;
        self
    }
}

/// Implement on the struct describing the form's text fields. Each file field is
/// declared once, for request validation and the OpenAPI request body.
pub trait MultipartModel: DeserializeOwned + Validate + JsonSchema {
    const FILES: &'static [FileField];
}

/// The filename and content type are supplied by the client, not filesystem paths
/// or proof of a particular format. `bytes` is bounded by the request body limit.
#[derive(Clone)]
pub struct UploadFile {
    pub filename: String,
    pub content_type: Option<String>,
    pub bytes: bytes::Bytes,
}

type Files = BTreeMap<&'static str, Vec<UploadFile>>;

/// Validated text fields and uploaded files, grouped by their wire names. A
/// non-repeated field keeps the last occurrence; a repeated field keeps wire order.
pub struct MultipartForm<T> {
    pub fields: T,
    files: Files,
}
impl<T> MultipartForm<T> {
    pub fn file(&self, name: &str) -> Option<&UploadFile> {
        self.files(name).first()
    }
    pub fn files(&self, name: &str) -> &[UploadFile] {
        self.files.get(name).map(Vec::as_slice).unwrap_or_default()
    }
    pub fn into_files(self) -> BTreeMap<&'static str, Vec<UploadFile>> {
        self.files
    }
}

pub(super) fn is_multipart(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<mime::Mime>().ok())
        .is_some_and(|m| m.type_() == mime::MULTIPART && m.subtype() == mime::FORM_DATA)
}

fn part_error(status: StatusCode) -> RequestError {
    if status == StatusCode::PAYLOAD_TOO_LARGE {
        return RequestError::transport(status);
    }
    RequestError::one(
        status,
        vec!["body".into()],
        "multipart",
        "Could not parse multipart form",
    )
}

pub(super) async fn read<S: Send + Sync>(
    req: Request,
    state: &S,
    definitions: &[FileField],
) -> Result<(String, Files), RequestError> {
    let mut multipart = Multipart::from_request(req, state)
        .await
        .map_err(|e| part_error(e.status()))?;
    let mut text = Vec::new();
    let mut files = Files::new();
    let mut nfiles = 0;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| part_error(e.status()))?
    {
        let name = field.name().unwrap_or("").to_owned();
        let def = definitions.iter().find(|d| d.name == name);
        let is_file = field.file_name().is_some();
        nfiles += usize::from(is_file);
        if nfiles > 1000 || (!is_file && text.len() >= 1000) {
            return Err(RequestError::one(
                StatusCode::BAD_REQUEST,
                vec!["body".into()],
                "multipart",
                "Too many multipart fields",
            ));
        }
        if let Some(def) = def {
            let Some(filename) = field.file_name().map(str::to_owned) else {
                let mut loc = vec!["body".into(), name.as_str().into()];
                if def.repeated {
                    loc.push(Location::Index(files.get(def.name).map_or(0, Vec::len)));
                }
                return Err(RequestError::one(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    loc,
                    "value_error",
                    "Expected an uploaded file",
                ));
            };
            let content_type = field.content_type().map(str::to_owned);
            let bytes = field.bytes().await.map_err(|e| part_error(e.status()))?;
            let entries = files.entry(def.name).or_default();
            if !def.repeated {
                entries.clear();
            }
            entries.push(UploadFile {
                filename,
                content_type,
                bytes,
            });
        } else if is_file {
            // A file is never silently converted into text or buffered under an
            // undeclared key. Discard its contents as the parser advances.
            continue;
        } else {
            let value = field.text().await.map_err(|e| part_error(e.status()))?;
            text.push((name, value));
        }
    }
    Ok((
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(text)
            .finish(),
        files,
    ))
}

impl<T: MultipartModel + Send, S: Send + Sync> FromRequest<S> for MultipartForm<T> {
    type Rejection = RequestError;
    async fn from_request(req: Request, state: &S) -> Result<Self, RequestError> {
        let (text, files) = if is_multipart(req.headers()) {
            read(req, state, T::FILES).await?
        } else {
            let bytes = bytes::Bytes::from_request(req, state)
                .await
                .map_err(|e| RequestError::transport(e.status()))?;
            if !bytes.is_empty() {
                return Err(RequestError::transport(StatusCode::UNSUPPORTED_MEDIA_TYPE));
            }
            (String::new(), Files::new())
        };
        let model = decode("body", text.as_bytes()).and_then(|v| validate(v, "body"));
        let mut missing = T::FILES
            .iter()
            .filter(|d| d.required && !files.contains_key(d.name))
            .map(|d| Issue {
                loc: vec!["body".into(), d.name.into()],
                kind: "missing".into(),
                msg: "Field required".into(),
                ctx: None,
            });
        match model {
            Err(mut err) => {
                err.detail.extend(missing);
                Err(err)
            }
            Ok(fields) => match missing.next() {
                Some(first) => Err(RequestError::issues(
                    std::iter::once(first).chain(missing).collect(),
                )),
                None => Ok(Self { fields, files }),
            },
        }
    }
}

impl<T: MultipartModel> ApiInput for MultipartForm<T> {
    fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        let mut schema = schemas.inline_input::<T>();
        assert!(
            schema["type"] == "object",
            "multipart fields must be a named struct"
        );
        let extra = schema.as_object_mut().unwrap();
        let mut required = extra
            .remove("required")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        let props = extra
            .entry("properties")
            .or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .expect("object properties");
        for field in T::FILES {
            let binary = serde_json::json!({"type":"string","format":"binary"});
            let file_schema = if field.repeated {
                serde_json::json!({"type":"array","items":binary})
            } else {
                binary
            };
            assert!(
                props.insert(field.name.into(), file_schema).is_none(),
                "duplicate multipart field '{}'",
                field.name
            );
            if field.required {
                required.push(Value::String(field.name.into()));
            }
        }
        if !required.is_empty() {
            extra.insert("required".into(), Value::Array(required));
        }
        op.body(true, "multipart/form-data", schema);
        op.validation_error();
        op.json_error::<RequestError>(400, "Invalid multipart form", schemas);
        op.json_error::<RequestError>(413, "Request body too large", schemas);
        op.json_error::<RequestError>(415, "Unsupported media type", schemas);
    }
}
