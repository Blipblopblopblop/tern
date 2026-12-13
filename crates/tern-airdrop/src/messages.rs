//! AirDrop HTTPS request and response bodies (binary property lists).
//!
//! Field names follow OpenDrop (TN-RES-002 S4). They are **unverified on
//! iOS 27** until E5. Every struct ignores unknown keys, and every field
//! the receiver does not strictly need is optional, so a newer iOS that
//! adds or drops fields is not rejected for that reason alone.

use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

/// Upper bound for any plist body we accept (the file icon is the big part).
pub const MAX_PLIST_BYTES: usize = 4 << 20;

#[derive(Debug)]
pub enum MessageError {
    TooLarge(usize),
    Plist(plist::Error),
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge(n) => write!(f, "plist body of {n} bytes exceeds limit"),
            Self::Plist(e) => write!(f, "bad plist: {e}"),
        }
    }
}

impl std::error::Error for MessageError {}

/// Parses a binary or XML plist body, with a size cap.
pub fn from_plist<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T, MessageError> {
    if body.len() > MAX_PLIST_BYTES {
        return Err(MessageError::TooLarge(body.len()));
    }
    plist::from_bytes(body).map_err(MessageError::Plist)
}

/// Serialises to a binary plist, the format AirDrop uses on the wire.
pub fn to_plist<T: Serialize>(value: &T) -> Vec<u8> {
    let mut out = Vec::new();
    plist::to_writer_binary(&mut out, value).expect("in-memory plist serialisation");
    out
}

/// `POST /Discover` body from the sender.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DiscoverRequest {
    /// Apple-signed record proving the sender's identity. Present when the
    /// sender has one; Tern never needs to validate it in Everyone mode.
    #[serde(
        rename = "SenderRecordData",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sender_record_data: Option<ByteBuf>,
}

/// Our reply to `/Discover`: this is what makes us appear in the share sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscoverResponse {
    #[serde(rename = "ReceiverComputerName")]
    pub receiver_computer_name: String,
    #[serde(rename = "ReceiverModelName")]
    pub receiver_model_name: String,
    /// JSON document describing which media formats we accept.
    #[serde(rename = "ReceiverMediaCapabilities")]
    pub receiver_media_capabilities: ByteBuf,
    /// Apple-signed identity record. Tern has none and leaves it out, which
    /// is why we can only be reached in "Everyone" mode.
    #[serde(
        rename = "ReceiverRecordData",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_record_data: Option<ByteBuf>,
}

impl DiscoverResponse {
    pub fn new(computer_name: &str, model_name: &str) -> Self {
        Self {
            receiver_computer_name: computer_name.to_string(),
            receiver_model_name: model_name.to_string(),
            receiver_media_capabilities: ByteBuf::from(br#"{"Version":1}"#.to_vec()),
            receiver_record_data: None,
        }
    }
}

/// One item the sender offers in `/Ask`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AskFile {
    #[serde(rename = "FileName", default)]
    pub file_name: String,
    /// Uniform Type Identifier, e.g. `public.jpeg`.
    #[serde(rename = "FileType", default)]
    pub file_type: String,
    /// Path of the item inside the upcoming CPIO archive.
    #[serde(rename = "FileBomPath", default)]
    pub file_bom_path: String,
    #[serde(rename = "FileIsDirectory", default)]
    pub file_is_directory: bool,
    #[serde(rename = "ConvertMediaFormats", default)]
    pub convert_media_formats: bool,
}

/// `POST /Ask` body: the sender asks whether we accept these files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AskRequest {
    #[serde(rename = "SenderComputerName", default)]
    pub sender_computer_name: String,
    #[serde(
        rename = "SenderModelName",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sender_model_name: Option<String>,
    #[serde(rename = "SenderID", default)]
    pub sender_id: String,
    #[serde(rename = "BundleID", default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    #[serde(rename = "ConvertMediaFormats", default)]
    pub convert_media_formats: bool,
    #[serde(rename = "Files", default)]
    pub files: Vec<AskFile>,
    /// URLs shared directly (links rather than files).
    #[serde(rename = "Items", default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<String>>,
    /// Preview thumbnail (JPEG 2000 in published captures).
    #[serde(rename = "FileIcon", default, skip_serializing_if = "Option::is_none")]
    pub file_icon: Option<ByteBuf>,
    #[serde(
        rename = "SenderRecordData",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sender_record_data: Option<ByteBuf>,
}

/// Our acceptance of an `/Ask`. Declining is an HTTP error status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AskResponse {
    #[serde(rename = "ReceiverComputerName")]
    pub receiver_computer_name: String,
    #[serde(rename = "ReceiverModelName")]
    pub receiver_model_name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_response_roundtrip_is_binary_plist() {
        let r = DiscoverResponse::new("ali-laptop", "Tern");
        let bytes = to_plist(&r);
        assert_eq!(&bytes[..8], b"bplist00");
        let back: DiscoverResponse = from_plist(&bytes).unwrap();
        assert_eq!(back, r);
        let v: plist::Value = plist::from_bytes(&bytes).unwrap();
        let d = v.as_dictionary().unwrap();
        assert!(d.get("ReceiverRecordData").is_none(), "no identity record");
        assert!(
            d.get("ReceiverMediaCapabilities")
                .unwrap()
                .as_data()
                .is_some()
        );
    }

    #[test]
    fn ask_request_tolerates_unknown_and_missing_keys() {
        let mut d = plist::Dictionary::new();
        d.insert("SenderComputerName".into(), "Ali's iPhone".into());
        d.insert("SenderID".into(), "abcdef123456".into());
        d.insert("SomeFieldFromIos27".into(), plist::Value::Integer(7.into()));
        let mut f = plist::Dictionary::new();
        f.insert("FileName".into(), "IMG_0001.HEIC".into());
        f.insert("FileType".into(), "public.heic".into());
        f.insert("FileBomPath".into(), "./IMG_0001.HEIC".into());
        f.insert("NewPerFileKey".into(), true.into());
        d.insert("Files".into(), plist::Value::Array(vec![f.into()]));
        let mut bytes = Vec::new();
        plist::Value::Dictionary(d)
            .to_writer_binary(&mut bytes)
            .unwrap();

        let a: AskRequest = from_plist(&bytes).unwrap();
        assert_eq!(a.sender_computer_name, "Ali's iPhone");
        assert_eq!(a.files.len(), 1);
        assert_eq!(a.files[0].file_bom_path, "./IMG_0001.HEIC");
        assert!(a.file_icon.is_none());
    }

    #[test]
    fn oversized_and_garbage_bodies_are_rejected() {
        assert!(matches!(
            from_plist::<AskRequest>(&vec![0u8; MAX_PLIST_BYTES + 1]),
            Err(MessageError::TooLarge(_))
        ));
        assert!(from_plist::<AskRequest>(b"not a plist").is_err());
    }
}
