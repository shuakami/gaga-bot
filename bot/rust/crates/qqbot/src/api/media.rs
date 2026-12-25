//! 富媒体上传，返回 `file_info` 给富媒体消息用。
//!
//! 三种方式：
//! - 分片上传（官方推荐）：`upload_prepare` → PUT 预签名 URL → `upload_part_finish` → `files` 合并
//! - URL 上传：平台自己去下载（渲染服务只监听本机，用不上）
//! - `file_data` base64 直传：老接口字段，文档已不再列出但线上仍接受；作为分片失败的兜底

use crate::{Client, Error, Result};
use base64::Engine;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use sha1::Sha1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FileType {
    Image = 1,
    Video = 2,
    Voice = 3,
    File = 4,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UploadResult {
    #[serde(default)]
    pub file_uuid: String,
    pub file_info: String,
    /// 秒；0 表示长期有效
    #[serde(default)]
    pub ttl: u64,
}

#[derive(Serialize)]
struct PrepareReq<'a> {
    file_type: u8,
    file_size: String,
    file_name: &'a str,
    md5: String,
    sha1: String,
    md5_10m: String,
}

#[derive(Deserialize)]
struct PrepareResp {
    upload_id: String,
    #[serde(default)]
    parts: Vec<UploadPart>,
}

#[derive(Deserialize)]
struct UploadPart {
    index: u32,
    presigned_url: String,
    block_size: String,
}

#[derive(Serialize)]
struct PartFinishReq<'a> {
    upload_id: &'a str,
    part_index: u32,
    block_size: String,
    md5: String,
}

#[derive(Serialize)]
struct MergeReq<'a> {
    file_type: u8,
    srv_send_msg: bool,
    file_name: &'a str,
    upload_id: &'a str,
}

#[derive(Serialize)]
struct UrlReq<'a> {
    file_type: u8,
    url: &'a str,
    srv_send_msg: bool,
}

#[derive(Serialize)]
struct Base64Req {
    file_type: u8,
    file_data: String,
    srv_send_msg: bool,
}

/// `scope` 是 `groups/{group_openid}` 或 `users/{user_openid}`。
pub(crate) struct MediaScope(pub String);

impl MediaScope {
    pub fn group(id: &str) -> Self {
        MediaScope(format!("/v2/groups/{id}"))
    }
    pub fn user(id: &str) -> Self {
        MediaScope(format!("/v2/users/{id}"))
    }
}

/// 上传能力；[`super::GroupApi`] / [`super::C2cApi`] 提供带 scope 的便捷方法。
impl Client {
    /// 分片上传；平台侧报错（非鉴权 / 频控）时退回 base64 直传。
    pub(crate) async fn upload_bytes(&self, scope: MediaScope, kind: FileType, file_name: &str, data: &[u8]) -> Result<UploadResult> {
        match upload_chunked(self, &scope, kind, file_name, data).await {
            Ok(r) => Ok(r),
            Err(e) if matches!(e, Error::Api { .. }) && !e.is_rate_limited() && !e.is_unauthorized() => {
                tracing::warn!(%e, "chunked upload failed, falling back to base64 file_data");
                upload_base64(self, &scope, kind, data).await
            }
            Err(e) => Err(e),
        }
    }

    pub(crate) async fn upload_url(&self, scope: MediaScope, kind: FileType, url: &str) -> Result<UploadResult> {
        self.post(&format!("{}/files", scope.0), &UrlReq { file_type: kind as u8, url, srv_send_msg: false }).await
    }
}

const MD5_10M_LEN: usize = 10_002_432;

fn md5_hex(b: &[u8]) -> String {
    hex::encode(Md5::digest(b))
}

async fn upload_chunked(c: &Client, scope: &MediaScope, kind: FileType, file_name: &str, data: &[u8]) -> Result<UploadResult> {
    let head = &data[..data.len().min(MD5_10M_LEN)];
    let prep: PrepareResp = c
        .post(
            &format!("{}/upload_prepare", scope.0),
            &PrepareReq {
                file_type: kind as u8,
                file_size: data.len().to_string(),
                file_name,
                md5: md5_hex(data),
                sha1: hex::encode(Sha1::digest(data)),
                md5_10m: md5_hex(head),
            },
        )
        .await?;
    if prep.parts.is_empty() {
        return Err(Error::Other("upload_prepare returned no parts".into()));
    }

    let mut offset = 0usize;
    let mut parts = prep.parts;
    parts.sort_by_key(|p| p.index);
    for part in &parts {
        let size: usize = part.block_size.parse().map_err(|_| Error::Other(format!("bad block_size {:?}", part.block_size)))?;
        let end = (offset + size).min(data.len());
        let chunk = &data[offset..end];
        let resp = c.raw().put(&part.presigned_url).body(chunk.to_vec()).send().await?;
        if !resp.status().is_success() {
            return Err(Error::Other(format!("presigned PUT part {} failed: {}", part.index, resp.status())));
        }
        let _: serde_json::Value = c
            .post(
                &format!("{}/upload_part_finish", scope.0),
                &PartFinishReq {
                    upload_id: &prep.upload_id,
                    part_index: part.index,
                    block_size: chunk.len().to_string(),
                    md5: md5_hex(chunk),
                },
            )
            .await?;
        offset = end;
    }

    c.post(&format!("{}/files", scope.0), &MergeReq { file_type: kind as u8, srv_send_msg: false, file_name, upload_id: &prep.upload_id })
        .await
}

async fn upload_base64(c: &Client, scope: &MediaScope, kind: FileType, data: &[u8]) -> Result<UploadResult> {
    c.post(
        &format!("{}/files", scope.0),
        &Base64Req { file_type: kind as u8, file_data: base64::engine::general_purpose::STANDARD.encode(data), srv_send_msg: false },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex::encode(Sha1::digest(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    }

    #[test]
    fn scopes() {
        assert_eq!(MediaScope::group("G").0, "/v2/groups/G");
        assert_eq!(MediaScope::user("U").0, "/v2/users/U");
    }
}
