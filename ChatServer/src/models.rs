use serde::Serialize;

/// Serializa exactamente con los mismos nombres de campo que espera ChatClient
/// (los getters de model.User del servidor Java).
#[derive(Clone, Debug, Serialize)]
pub struct User {
    #[serde(rename = "idUser")]
    pub id_user: i32,
    pub name: String,
    pub email: String,
    pub password: Option<String>,
    #[serde(rename = "isConnected")]
    pub is_connected: bool,
    #[serde(rename = "lastAccess")]
    pub last_access: Option<String>,
}

impl User {
    pub fn without_password(mut self) -> Self {
        self.password = None;
        self
    }
}

#[derive(Clone, Debug)]
pub struct MessageRow {
    pub id_sender: i32,
    pub content: String,
    pub sent_date: String,
}

#[derive(Clone, Debug)]
pub struct GroupItem {
    pub id: i32,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct PendingFriendRequest {
    pub id: i32,
    pub sender: User,
}

#[derive(Clone, Debug)]
pub struct SentFriendRequest {
    pub id: i32,
    pub status: String,
    pub target: User,
}

#[derive(Clone, Debug)]
pub struct PendingGroupInvitation {
    pub id: i32,
    pub group_id: i32,
    pub group_title: String,
    pub owner: User,
}

#[derive(Clone, Debug)]
pub struct GroupMemberInvitation {
    pub status: String,
    pub invited: User,
}
