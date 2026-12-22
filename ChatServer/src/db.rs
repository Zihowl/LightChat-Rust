use crate::models::*;
use sqlx::mysql::MySqlRow;
use sqlx::{MySqlPool, Row};

pub type Pool = MySqlPool;

const USER_COLS: &str = "id_user, name, email, is_connected, DATE_FORMAT(last_access, '%Y-%m-%d %H:%i:%s') AS last_access";
const USER_COLS_FULL: &str = "id_user, name, email, password, is_connected, DATE_FORMAT(last_access, '%Y-%m-%d %H:%i:%s') AS last_access";

fn map_user(row: &MySqlRow, with_password: bool) -> Result<User, sqlx::Error> {
    let password = if with_password {
        row.try_get::<Option<String>, _>("password")?
    } else {
        None
    };
    Ok(User {
        id_user: row.try_get("id_user")?,
        name: row.try_get("name")?,
        email: row.try_get("email")?,
        password,
        is_connected: row.try_get("is_connected")?,
        last_access: row.try_get::<Option<String>, _>("last_access")?,
    })
}

// ------------------------------------------------------------------ UserDAO

pub async fn insert_user(pool: &Pool, name: &str, email: &str, password: &str, is_connected: bool) -> bool {
    let sql = "INSERT INTO users (name, email, password, is_connected) VALUES (?, ?, ?, ?)";
    match sqlx::query(sql)
        .bind(name)
        .bind(email)
        .bind(password)
        .bind(is_connected)
        .execute(pool)
        .await
    {
        Ok(_) => true,
        Err(e) => {
            println!("[UserDAO] Error al insertar usuario: {}", e);
            false
        }
    }
}

pub async fn get_all_users(pool: &Pool) -> Vec<User> {
    let sql = format!("SELECT {} FROM users", USER_COLS);
    match sqlx::query(&sql).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| map_user(r, false).map_err(|e| println!("[UserDAO] {}", e)).ok())
            .collect(),
        Err(e) => {
            println!("[UserDAO] Error al obtener usuarios: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_all_users_not_email(pool: &Pool, email: &str) -> Vec<User> {
    let sql = format!("SELECT {} FROM users WHERE email <> ?", USER_COLS);
    match sqlx::query(&sql).bind(email).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| map_user(r, false).map_err(|e| println!("[UserDAO] {}", e)).ok())
            .collect(),
        Err(e) => {
            println!("[UserDAO] Error al obtener usuarios: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_user_by_id(pool: &Pool, id_user: i32) -> Option<User> {
    let sql = format!("SELECT {} FROM users WHERE id_user = ?", USER_COLS_FULL);
    match sqlx::query(&sql).bind(id_user).fetch_optional(pool).await {
        Ok(Some(row)) => map_user(&row, true).map_err(|e| println!("[UserDAO] {}", e)).ok(),
        Ok(None) => None,
        Err(e) => {
            println!("[UserDAO] Error al obtener usuario: {}", e);
            None
        }
    }
}

pub async fn get_user_by_email(pool: &Pool, email: &str) -> Option<User> {
    let sql = format!("SELECT {} FROM users WHERE email = ?", USER_COLS_FULL);
    match sqlx::query(&sql).bind(email).fetch_optional(pool).await {
        Ok(Some(row)) => map_user(&row, true).map_err(|e| println!("[UserDAO] {}", e)).ok(),
        Ok(None) => None,
        Err(e) => {
            println!("[UserDAO] Error al obtener usuario: {}", e);
            None
        }
    }
}

pub async fn change_password(pool: &Pool, email: &str, new_password: &str) -> bool {
    if get_user_by_email(pool, email).await.is_none() {
        return false;
    }
    let sql = "UPDATE users SET password = ? WHERE email = ?";
    match sqlx::query(sql).bind(new_password).bind(email).execute(pool).await {
        Ok(_) => true,
        Err(e) => {
            println!("[UserDAO] Error al cambiar contraseña: {}", e);
            false
        }
    }
}

pub async fn change_is_connected(pool: &Pool, email: &str, status: bool) -> bool {
    let sql = "UPDATE users SET is_connected = ? WHERE email = ?";
    match sqlx::query(sql).bind(status).bind(email).execute(pool).await {
        Ok(_) => true,
        Err(e) => {
            println!("[UserDAO] Error al actualizar is_connected: {}", e);
            false
        }
    }
}

// --------------------------------------------------------------- MessageDAO

pub async fn insert_message(pool: &Pool, id_conversation: i32, id_sender: i32, content: &str) -> bool {
    let sql = "INSERT INTO messages (id_conversation, id_sender, content) VALUES (?, ?, ?)";
    match sqlx::query(sql)
        .bind(id_conversation)
        .bind(id_sender)
        .bind(content)
        .execute(pool)
        .await
    {
        Ok(_) => true,
        Err(e) => {
            println!("[MessageDAO] Error al insertar mensaje: {}", e);
            false
        }
    }
}

pub async fn get_messages_by_conversation(pool: &Pool, id_conversation: i32) -> Vec<MessageRow> {
    let sql = "SELECT id_message, id_conversation, id_sender, content, \
               DATE_FORMAT(sent_date, '%Y-%m-%d %H:%i:%s') AS sent_date \
               FROM messages WHERE id_conversation = ? ORDER BY sent_date ASC, id_message ASC";
    match sqlx::query(sql).bind(id_conversation).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                Some(MessageRow {
                    id_sender: r.try_get("id_sender").ok()?,
                    content: r.try_get("content").ok()?,
                    sent_date: r.try_get("sent_date").ok()?,
                })
            })
            .collect(),
        Err(e) => {
            println!("[MessageDAO] Error al obtener mensajes: {}", e);
            Vec::new()
        }
    }
}

// ---------------------------------------------------------- ConversationDAO

pub async fn create_direct_conversation(pool: &Pool, conv_type: &str) -> i32 {
    let sql = "INSERT INTO conversations (id_group, type, last_seen) VALUES (NULL, ?, NOW())";
    match sqlx::query(sql).bind(conv_type).execute(pool).await {
        Ok(res) => {
            let id = res.last_insert_id() as i32;
            if id > 0 { id } else { -1 }
        }
        Err(e) => {
            println!("[ConversationDAO] Error al crear conversación directa: {}", e);
            -1
        }
    }
}

pub async fn create_group_conversation(pool: &Pool, id_group: i32) -> i32 {
    let sql = "INSERT INTO conversations (id_group, type, last_seen) VALUES (?, 'GROUP', NOW())";
    match sqlx::query(sql).bind(id_group).execute(pool).await {
        Ok(res) => {
            let id = res.last_insert_id() as i32;
            if id > 0 { id } else { -1 }
        }
        Err(e) => {
            println!("[ConversationDAO] Error al crear conversación de grupo: {}", e);
            -1
        }
    }
}

pub async fn get_conversation_id_by_users_and_type(
    pool: &Pool,
    id_user1: i32,
    id_user2: i32,
    conv_type: &str,
) -> i32 {
    let sql = "SELECT c.id_conversation FROM conversations c \
               JOIN conversation_members mc ON c.id_conversation = mc.id_conversation \
               WHERE mc.id_user IN (?, ?) AND c.type = ? \
               GROUP BY c.id_conversation HAVING COUNT(DISTINCT mc.id_user) = 2";
    match sqlx::query(sql)
        .bind(id_user1)
        .bind(id_user2)
        .bind(conv_type)
        .fetch_optional(pool)
        .await
    {
        Ok(Some(row)) => row.try_get("id_conversation").unwrap_or(-1),
        Ok(None) => -1,
        Err(e) => {
            println!("[ConversationDAO] Error al buscar conversación: {}", e);
            -1
        }
    }
}

pub async fn get_conversation_id_by_group(pool: &Pool, id_group: i32) -> i32 {
    let sql = "SELECT id_conversation FROM conversations WHERE id_group = ? AND type = 'GROUP'";
    match sqlx::query(sql).bind(id_group).fetch_optional(pool).await {
        Ok(Some(row)) => row.try_get("id_conversation").unwrap_or(-1),
        Ok(None) => -1,
        Err(e) => {
            println!("[ConversationDAO] Error al buscar conversación de grupo: {}", e);
            -1
        }
    }
}

pub async fn get_direct_conversations_by_user_and_type(pool: &Pool, id_user: i32, conv_type: &str) -> Vec<i32> {
    let sql = "SELECT c.id_conversation FROM conversations c \
               JOIN conversation_members mc ON c.id_conversation = mc.id_conversation \
               WHERE mc.id_user = ? AND c.type = ?";
    match sqlx::query(sql).bind(id_user).bind(conv_type).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| r.try_get::<i32, _>("id_conversation").ok())
            .collect(),
        Err(e) => {
            println!("[ConversationDAO] Error al obtener conversaciones por tipo: {}", e);
            Vec::new()
        }
    }
}

pub async fn update_last_seen(pool: &Pool, id_conversation: i32) {
    let sql = "UPDATE conversations SET last_seen = NOW() WHERE id_conversation = ?";
    if let Err(e) = sqlx::query(sql).bind(id_conversation).execute(pool).await {
        println!("[ConversationDAO] Error al actualizar last_seen: {}", e);
    }
}

pub async fn delete_conversation(pool: &Pool, id_conversation: i32) {
    let result: Result<(), sqlx::Error> = async {
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM messages WHERE id_conversation = ?")
            .bind(id_conversation)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM conversation_members WHERE id_conversation = ?")
            .bind(id_conversation)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM conversations WHERE id_conversation = ?")
            .bind(id_conversation)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    match result {
        Ok(()) => println!("[ConversationDAO] Conversación {} eliminada completamente.", id_conversation),
        Err(e) => println!("[ConversationDAO] Error al eliminar conversación, rollback aplicado: {}", e),
    }
}

// ---------------------------------------------------- ConversationMemberDAO

pub async fn is_member(pool: &Pool, id_user: i32, id_conversation: i32) -> bool {
    let sql = "SELECT COUNT(*) AS cnt FROM conversation_members WHERE id_user = ? AND id_conversation = ?";
    match sqlx::query(sql).bind(id_user).bind(id_conversation).fetch_one(pool).await {
        Ok(row) => row.try_get::<i64, _>("cnt").unwrap_or(0) > 0,
        Err(e) => {
            println!("[ConversationMemberDAO] Error al verificar membresía: {}", e);
            false
        }
    }
}

pub async fn add_member(pool: &Pool, id_user: i32, id_conversation: i32) {
    if is_member(pool, id_user, id_conversation).await {
        println!(
            "[ConversationMemberDAO] Usuario {} ya es miembro de conversación {}. Operación ignorada.",
            id_user, id_conversation
        );
        return;
    }
    let sql = "INSERT INTO conversation_members (id_user, id_conversation) VALUES (?, ?)";
    match sqlx::query(sql).bind(id_user).bind(id_conversation).execute(pool).await {
        Ok(_) => println!(
            "[ConversationMemberDAO] Usuario {} agregado a conversación {}",
            id_user, id_conversation
        ),
        Err(e) => println!("[ConversationMemberDAO] Error al agregar miembro: {}", e),
    }
}

pub async fn get_members_by_conversation(pool: &Pool, id_conversation: i32) -> Vec<User> {
    let sql = "SELECT u.id_user, u.name, u.email, u.is_connected, \
               DATE_FORMAT(u.last_access, '%Y-%m-%d %H:%i:%s') AS last_access \
               FROM conversation_members mc JOIN users u ON mc.id_user = u.id_user \
               WHERE mc.id_conversation = ?";
    match sqlx::query(sql).bind(id_conversation).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| map_user(r, false).map_err(|e| println!("[ConversationMemberDAO] {}", e)).ok())
            .collect(),
        Err(e) => {
            println!("[ConversationMemberDAO] Error al obtener miembros: {}", e);
            Vec::new()
        }
    }
}

pub async fn remove_member(pool: &Pool, id_user: i32, id_conversation: i32) {
    let sql = "DELETE FROM conversation_members WHERE id_user = ? AND id_conversation = ?";
    match sqlx::query(sql).bind(id_user).bind(id_conversation).execute(pool).await {
        Ok(res) => println!(
            "[ConversationMemberDAO] Usuario {} eliminado de conversación {} ({} fila/s).",
            id_user, id_conversation, res.rows_affected()
        ),
        Err(e) => println!("[ConversationMemberDAO] Error al eliminar miembro: {}", e),
    }
}

// ------------------------------------------------------------- FriendshipDAO

pub async fn are_friends(pool: &Pool, id_user1: i32, id_user2: i32) -> bool {
    let sql = "SELECT COUNT(*) AS cnt FROM friendships \
               WHERE ((id_sender = ? AND id_receiver = ?) OR (id_sender = ? AND id_receiver = ?)) \
               AND status = 'APPROVED'";
    match sqlx::query(sql)
        .bind(id_user1)
        .bind(id_user2)
        .bind(id_user2)
        .bind(id_user1)
        .fetch_one(pool)
        .await
    {
        Ok(row) => row.try_get::<i64, _>("cnt").unwrap_or(0) > 0,
        Err(e) => {
            println!("[FriendshipDAO] Error al verificar amistad: {}", e);
            false
        }
    }
}

pub async fn request_already_exists(pool: &Pool, id_sender: i32, id_receiver: i32) -> bool {
    let sql = "SELECT COUNT(*) AS cnt FROM friendships \
               WHERE (id_sender = ? AND id_receiver = ?) OR (id_sender = ? AND id_receiver = ?)";
    match sqlx::query(sql)
        .bind(id_sender)
        .bind(id_receiver)
        .bind(id_receiver)
        .bind(id_sender)
        .fetch_one(pool)
        .await
    {
        Ok(row) => row.try_get::<i64, _>("cnt").unwrap_or(0) > 0,
        Err(e) => {
            println!("[FriendshipDAO] Error al verificar solicitud existente: {}", e);
            false
        }
    }
}

async fn get_request_id(pool: &Pool, id_sender: i32, id_receiver: i32) -> i32 {
    let sql = "SELECT id_friendship FROM friendships WHERE id_sender = ? AND id_receiver = ? \
               ORDER BY id_friendship DESC LIMIT 1";
    match sqlx::query(sql).bind(id_sender).bind(id_receiver).fetch_optional(pool).await {
        Ok(Some(row)) => row.try_get("id_friendship").unwrap_or(-1),
        Ok(None) => -1,
        Err(e) => {
            println!("[FriendshipDAO] Error al recuperar id de solicitud: {}", e);
            -1
        }
    }
}

pub async fn send_friend_request(pool: &Pool, id_sender: i32, id_receiver: i32) -> i32 {
    let sql = "INSERT INTO friendships (id_sender, id_receiver, status) VALUES (?, ?, 'PENDING')";
    let mut id = match sqlx::query(sql).bind(id_sender).bind(id_receiver).execute(pool).await {
        Ok(res) => {
            if res.rows_affected() == 0 {
                return -1;
            }
            let generated = res.last_insert_id() as i32;
            if generated > 0 {
                generated
            } else {
                get_request_id(pool, id_sender, id_receiver).await
            }
        }
        Err(e) => {
            println!("[FriendshipDAO] Error al enviar solicitud: {}", e);
            return -1;
        }
    };
    if id == -1 {
        id = get_request_id(pool, id_sender, id_receiver).await;
    }
    if id != -1 {
        println!(
            "[FriendshipDAO] Solicitud {} enviada de {} a {}",
            id, id_sender, id_receiver
        );
    }
    id
}

pub async fn get_friends_by_user(pool: &Pool, id_user: i32) -> Vec<User> {
    let sql = "SELECT \
        CASE WHEN f.id_sender = ? THEN u2.id_user      ELSE u1.id_user      END AS id_user, \
        CASE WHEN f.id_sender = ? THEN u2.name         ELSE u1.name         END AS name, \
        CASE WHEN f.id_sender = ? THEN u2.email        ELSE u1.email        END AS email, \
        CASE WHEN f.id_sender = ? THEN u2.is_connected ELSE u1.is_connected END AS is_connected, \
        CASE WHEN f.id_sender = ? THEN DATE_FORMAT(u2.last_access, '%Y-%m-%d %H:%i:%s') \
                                    ELSE DATE_FORMAT(u1.last_access, '%Y-%m-%d %H:%i:%s') END AS last_access \
        FROM friendships f \
        JOIN users u1 ON f.id_sender = u1.id_user \
        JOIN users u2 ON f.id_receiver = u2.id_user \
        WHERE (f.id_sender = ? OR f.id_receiver = ?) AND f.status = 'APPROVED'";
    let query = sqlx::query(sql);
    let query = (1..=7).fold(query, |q, _| q.bind(id_user));
    match query.fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| map_user(r, false).map_err(|e| println!("[FriendshipDAO] {}", e)).ok())
            .collect(),
        Err(e) => {
            println!("[FriendshipDAO] Error al obtener amigos: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_pending_requests(pool: &Pool, id_receiver: i32) -> Vec<PendingFriendRequest> {
    let sql = "SELECT f.id_friendship, u.id_user, u.name, u.email, u.is_connected, \
               DATE_FORMAT(u.last_access, '%Y-%m-%d %H:%i:%s') AS last_access \
               FROM friendships f JOIN users u ON f.id_sender = u.id_user \
               WHERE f.id_receiver = ? AND f.status = 'PENDING'";
    match sqlx::query(sql).bind(id_receiver).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                let id = r.try_get("id_friendship").ok()?;
                let sender = map_user(r, false).ok()?;
                Some(PendingFriendRequest { id, sender })
            })
            .collect(),
        Err(e) => {
            println!("[FriendshipDAO] Error al obtener solicitudes pendientes: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_sent_requests(pool: &Pool, id_sender: i32) -> Vec<SentFriendRequest> {
    let sql = "SELECT f.id_friendship, f.status, u.id_user, u.name, u.email, u.is_connected, \
               DATE_FORMAT(u.last_access, '%Y-%m-%d %H:%i:%s') AS last_access \
               FROM friendships f JOIN users u ON f.id_receiver = u.id_user \
               WHERE f.id_sender = ?";
    match sqlx::query(sql).bind(id_sender).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                let id = r.try_get("id_friendship").ok()?;
                let status = r.try_get("status").ok()?;
                let target = map_user(r, false).ok()?;
                Some(SentFriendRequest { id, status, target })
            })
            .collect(),
        Err(e) => {
            println!("[FriendshipDAO] Error al obtener solicitudes enviadas: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_users_of_request(pool: &Pool, id_friendship: i32) -> Option<(i32, i32)> {
    let sql = "SELECT id_sender, id_receiver FROM friendships WHERE id_friendship = ?";
    match sqlx::query(sql).bind(id_friendship).fetch_optional(pool).await {
        Ok(Some(row)) => Some((row.try_get("id_sender").ok()?, row.try_get("id_receiver").ok()?)),
        Ok(None) => None,
        Err(e) => {
            println!("[FriendshipDAO] Error al obtener usuarios de la solicitud: {}", e);
            None
        }
    }
}

pub async fn update_friendship_status(pool: &Pool, id_friendship: i32, status: &str) {
    let sql = "UPDATE friendships SET status = ? WHERE id_friendship = ?";
    if let Err(e) = sqlx::query(sql).bind(status).bind(id_friendship).execute(pool).await {
        println!("[FriendshipDAO] Error al actualizar estado: {}", e);
    }
}

// ------------------------------------------------------------------ GroupDAO

pub async fn create_group(pool: &Pool, title: &str, id_owner: i32) -> i32 {
    let sql = "INSERT INTO chat_groups (title, id_owner) VALUES (?, ?)";
    match sqlx::query(sql).bind(title).bind(id_owner).execute(pool).await {
        Ok(res) => {
            let id = res.last_insert_id() as i32;
            if id > 0 { id } else { -1 }
        }
        Err(e) => {
            println!("[GroupDAO] Error al crear grupo: {}", e);
            -1
        }
    }
}

pub async fn get_owner_id(pool: &Pool, id_group: i32) -> i32 {
    let sql = "SELECT id_owner FROM chat_groups WHERE id_group = ?";
    match sqlx::query(sql).bind(id_group).fetch_optional(pool).await {
        Ok(Some(row)) => row.try_get("id_owner").unwrap_or(-1),
        Ok(None) => -1,
        Err(e) => {
            println!("[GroupDAO] Error al obtener owner: {}", e);
            -1
        }
    }
}

pub async fn is_group_owner(pool: &Pool, id_group: i32, id_user: i32) -> bool {
    get_owner_id(pool, id_group).await == id_user
}

pub async fn group_exists(pool: &Pool, id_group: i32) -> bool {
    get_owner_id(pool, id_group).await != -1
}

pub async fn get_groups_by_user(pool: &Pool, id_user: i32) -> Vec<GroupItem> {
    let sql = "SELECT id_group, title FROM chat_groups WHERE id_owner = ? \
               UNION \
               SELECT g.id_group, g.title FROM chat_groups g \
               JOIN group_invitations gi ON g.id_group = gi.id_group \
               WHERE gi.id_invited = ? AND gi.status = 'APPROVED'";
    match sqlx::query(sql).bind(id_user).bind(id_user).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                Some(GroupItem {
                    id: r.try_get("id_group").ok()?,
                    title: r.try_get("title").ok()?,
                })
            })
            .collect(),
        Err(e) => {
            println!("[GroupDAO] Error al obtener grupos del usuario: {}", e);
            Vec::new()
        }
    }
}

pub async fn count_approved_members(pool: &Pool, id_group: i32) -> i32 {
    let sql = "SELECT COUNT(*) AS cnt FROM group_invitations WHERE id_group = ? AND status = 'APPROVED'";
    match sqlx::query(sql).bind(id_group).fetch_one(pool).await {
        Ok(row) => row.try_get::<i64, _>("cnt").unwrap_or(0) as i32 + 1, // +1 por el creador
        Err(e) => {
            println!("[GroupDAO] Error al contar miembros: {}", e);
            0
        }
    }
}

pub async fn delete_group(pool: &Pool, id_group: i32) {
    let sql = "DELETE FROM chat_groups WHERE id_group = ?";
    match sqlx::query(sql).bind(id_group).execute(pool).await {
        Ok(res) => println!(
            "[GroupDAO] Grupo {} eliminado ({} fila/s).",
            id_group, res.rows_affected()
        ),
        Err(e) => println!("[GroupDAO] Error al eliminar grupo: {}", e),
    }
}

// -------------------------------------------------------- GroupInvitationDAO

pub async fn invitation_exists(pool: &Pool, id_group: i32, id_invited: i32) -> bool {
    let sql = "SELECT COUNT(*) AS cnt FROM group_invitations WHERE id_group = ? AND id_invited = ?";
    match sqlx::query(sql).bind(id_group).bind(id_invited).fetch_one(pool).await {
        Ok(row) => row.try_get::<i64, _>("cnt").unwrap_or(0) > 0,
        Err(e) => {
            println!("[GroupInvitationDAO] Error al verificar invitación: {}", e);
            false
        }
    }
}

pub async fn invite(pool: &Pool, id_group: i32, id_invited: i32) -> i32 {
    if invitation_exists(pool, id_group, id_invited).await {
        println!(
            "[GroupInvitationDAO] Ya existe invitación de grupo {} para usuario {}",
            id_group, id_invited
        );
        return -1;
    }
    let sql = "INSERT INTO group_invitations (id_group, id_invited, status) VALUES (?, ?, 'PENDING')";
    match sqlx::query(sql).bind(id_group).bind(id_invited).execute(pool).await {
        Ok(res) => {
            let id = res.last_insert_id() as i32;
            if id > 0 { id } else { -1 }
        }
        Err(e) => {
            println!("[GroupInvitationDAO] Error al invitar: {}", e);
            -1
        }
    }
}

pub async fn get_pending_invitations_by_user(pool: &Pool, id_invited: i32) -> Vec<PendingGroupInvitation> {
    let sql = "SELECT gi.id_invitation, gi.status, g.id_group, g.title, \
               o.id_user AS owner_id, o.name AS owner_name, o.email AS owner_email \
               FROM group_invitations gi \
               JOIN chat_groups g ON gi.id_group = g.id_group \
               JOIN users o ON g.id_owner = o.id_user \
               WHERE gi.id_invited = ? AND gi.status = 'PENDING'";
    match sqlx::query(sql).bind(id_invited).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                Some(PendingGroupInvitation {
                    id: r.try_get("id_invitation").ok()?,
                    group_id: r.try_get("id_group").ok()?,
                    group_title: r.try_get("title").ok()?,
                    owner: User {
                        id_user: r.try_get("owner_id").ok()?,
                        name: r.try_get("owner_name").ok()?,
                        email: r.try_get("owner_email").ok()?,
                        password: None,
                        is_connected: false,
                        last_access: None,
                    },
                })
            })
            .collect(),
        Err(e) => {
            println!("[GroupInvitationDAO] Error al obtener invitaciones del usuario: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_invitations_by_group(pool: &Pool, id_group: i32) -> Vec<GroupMemberInvitation> {
    let sql = "SELECT gi.id_invitation, gi.status, u.id_user, u.name, u.email, u.is_connected, \
               DATE_FORMAT(u.last_access, '%Y-%m-%d %H:%i:%s') AS last_access \
               FROM group_invitations gi JOIN users u ON gi.id_invited = u.id_user \
               WHERE gi.id_group = ?";
    match sqlx::query(sql).bind(id_group).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| {
                let status = r.try_get("status").ok()?;
                let invited = map_user(r, false).ok()?;
                Some(GroupMemberInvitation { status, invited })
            })
            .collect(),
        Err(e) => {
            println!("[GroupInvitationDAO] Error al obtener invitaciones del grupo: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_invitation_target(pool: &Pool, id_invitation: i32) -> Option<(i32, i32)> {
    let sql = "SELECT id_group, id_invited FROM group_invitations WHERE id_invitation = ?";
    match sqlx::query(sql).bind(id_invitation).fetch_optional(pool).await {
        Ok(Some(row)) => Some((row.try_get("id_group").ok()?, row.try_get("id_invited").ok()?)),
        Ok(None) => None,
        Err(e) => {
            println!("[GroupInvitationDAO] Error al obtener objetivo de invitación: {}", e);
            None
        }
    }
}

pub async fn update_invitation_status(pool: &Pool, id_invitation: i32, status: &str) {
    let sql = "UPDATE group_invitations SET status = ? WHERE id_invitation = ?";
    if let Err(e) = sqlx::query(sql).bind(status).bind(id_invitation).execute(pool).await {
        println!("[GroupInvitationDAO] Error al actualizar estado: {}", e);
    }
}

pub async fn count_pending_invitations(pool: &Pool, id_group: i32) -> i32 {
    let sql = "SELECT COUNT(*) AS cnt FROM group_invitations WHERE id_group = ? AND status = 'PENDING'";
    match sqlx::query(sql).bind(id_group).fetch_one(pool).await {
        Ok(row) => row.try_get::<i64, _>("cnt").unwrap_or(0) as i32,
        Err(e) => {
            println!("[GroupInvitationDAO] Error al contar pendientes: {}", e);
            0
        }
    }
}

pub async fn get_invited_user_ids(pool: &Pool, id_group: i32) -> Vec<i32> {
    let sql = "SELECT id_invited FROM group_invitations WHERE id_group = ?";
    match sqlx::query(sql).bind(id_group).fetch_all(pool).await {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| r.try_get::<i32, _>("id_invited").ok())
            .collect(),
        Err(e) => {
            println!("[GroupInvitationDAO] Error al obtener invitados: {}", e);
            Vec::new()
        }
    }
}

pub async fn remove_invitation(pool: &Pool, id_group: i32, id_invited: i32) {
    let sql = "DELETE FROM group_invitations WHERE id_group = ? AND id_invited = ?";
    if let Err(e) = sqlx::query(sql).bind(id_group).bind(id_invited).execute(pool).await {
        println!("[GroupInvitationDAO] Error al eliminar invitación: {}", e);
    }
}

pub async fn delete_invitations_by_group(pool: &Pool, id_group: i32) {
    let sql = "DELETE FROM group_invitations WHERE id_group = ?";
    if let Err(e) = sqlx::query(sql).bind(id_group).execute(pool).await {
        println!("[GroupInvitationDAO] Error al eliminar invitaciones del grupo: {}", e);
    }
}

// --------------------------------------------------------- ServerEventDAO

pub async fn insert_event(pool: &Pool, event_type: &str, description: &str) {
    let sql = "INSERT INTO server_events (type, description) VALUES (?, ?)";
    if let Err(e) = sqlx::query(sql).bind(event_type).bind(description).execute(pool).await {
        println!("[ServerEventDAO] Error al insertar evento: {}", e);
    }
}
