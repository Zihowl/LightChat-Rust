use crate::db;
use crate::server::{log_console, AppState, ClientSession};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

fn str_field(value: &Value, key: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("campo '{}' ausente o inválido", key))
}

fn i32_field(value: &Value, key: &str) -> Result<i32, String> {
    match value.get(key) {
        Some(Value::Number(n)) => n
            .as_i64()
            .map(|v| v as i32)
            .ok_or_else(|| format!("campo '{}' no es entero", key)),
        Some(Value::String(s)) => s
            .parse::<i32>()
            .map_err(|_| format!("campo '{}' no es entero", key)),
        _ => Err(format!("campo '{}' ausente o inválido", key)),
    }
}

fn bool_field(value: &Value, key: &str) -> Result<bool, String> {
    value
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("campo '{}' ausente o inválido", key))
}

fn send_error(session: &Arc<ClientSession>, error_type: &str, message: &str) {
    let body = json!({"type": error_type, "message": message});
    session.send_message(body.to_string());
}

pub async fn handle_line(session: &Arc<ClientSession>, raw: &str) {
    let root: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            log_console(format!("Advertencia: El mensaje recibido no es un JSON válido. {}", e));
            return;
        }
    };
    let Some(tipo) = root.get("type").and_then(Value::as_str) else {
        return;
    };
    let result = match tipo {
        "LOGIN" => handle_login(session, &root).await,
        "SIGNUP" => handle_signup(session, &root).await,
        "RECOVER_PASSWORD" => handle_recover_password(session, &root).await,
        "LOGOUT_REQUEST" => handle_logout(session, &root).await,
        "FETCH_ALL_USERS" => handle_fetch_all_users(session, &root).await,
        "SEND_MESSAGE" => handle_send_message(session, &root).await,
        "SEND_FRIEND_REQUEST" => handle_send_friend_request(session, &root).await,
        "FETCH_FRIEND_REQUESTS" => handle_fetch_friend_requests(session, &root).await,
        "RESPOND_FRIEND_REQUEST" => handle_respond_friend_request(session, &root).await,
        "FETCH_FRIENDS" => handle_fetch_friends(session, &root).await,
        "FETCH_CONVERSATION_HISTORY" => handle_fetch_conversation_history(session, &root).await,
        "CREATE_GROUP" => handle_create_group(session, &root).await,
        "INVITE_TO_GROUP" => handle_invite_to_group(session, &root).await,
        "FETCH_GROUP_INVITATIONS" => handle_fetch_group_invitations(session, &root).await,
        "RESPOND_GROUP_INVITATION" => handle_respond_group_invitation(session, &root).await,
        "FETCH_GROUPS" => handle_fetch_groups(session, &root).await,
        "FETCH_GROUP_MEMBERS" => handle_fetch_group_members(session, &root).await,
        "LEAVE_GROUP" => handle_leave_group(session, &root).await,
        "DELETE_GROUP" => handle_delete_group(session, &root).await,
        "FETCH_GROUP_HISTORY" => handle_fetch_group_history(session, &root).await,
        _ => Ok(()),
    };
    if let Err(e) = result {
        log_console(format!("Advertencia: El mensaje recibido no es un JSON válido. {}", e));
    }
}

// ------------------------------------------------------------------ auth

async fn handle_login(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let email = str_field(root, "email")?;
    let password = str_field(root, "password")?;
    log_console(format!(
        "[Cliente #{}] LOGIN REQUEST: Email: {} Password: {}",
        session.id, email, password
    ));

    let Some(user) = db::get_user_by_email(&session.state.pool, &email).await else {
        session.state.log_event(
            "AUTH_FAILURE",
            &format!("Intento de inicio de sesión fallido para {}", email),
        );
        session.send_message(
            "{\"type\": \"LOGIN_ERROR\", \"message\": \"Credenciales incorrectas\"}".to_string(),
        );
        return Ok(());
    };

    if user.password.as_deref() != Some(password.as_str()) {
        session.state.log_event(
            "AUTH_FAILURE",
            &format!("Intento de inicio de sesión fallido para {}", email),
        );
        session.send_message(
            "{\"type\": \"LOGIN_ERROR\", \"message\": \"Credenciales incorrectas\"}".to_string(),
        );
        return Ok(());
    }

    log_console(format!(
        "[Cliente #{}] LOGIN SUCCESS: For {}",
        session.id, email
    ));
    db::change_is_connected(&session.state.pool, &email, true).await;
    session.set_email(Some(email.clone()));
    session.state.register_email(&email, session);

    let response = json!({
        "type": "LOGIN_SUCCESS",
        "message": "Bienvenido",
        "user": user.without_password(),
    });
    session.send_message(response.to_string());
    session.state.broadcast_user_status();
    Ok(())
}

async fn handle_signup(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let name = str_field(root, "name")?;
    let email = str_field(root, "email")?;
    let password = str_field(root, "password")?;
    log_console(format!(
        "[Cliente #{}] SIGNUP REQUEST: Name{}Email: {} Password: {}",
        session.id, name, email, password
    ));
    if db::insert_user(&session.state.pool, &name, &email, &password, false).await {
        log_console(format!("[Cliente #{}] SIGNUP_SUCCESS: For {}", session.id, email));
        session.send_message("{\"type\": \"SIGNUP_SUCCESS\"}".to_string());
    } else {
        log_console(format!("[Cliente #{}] SIGNUP_ERROR: For {}", session.id, email));
        session.send_message("{\"type\": \"SIGNUP_ERROR\"}".to_string());
    }
    Ok(())
}

async fn handle_recover_password(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let email = str_field(root, "email")?;
    let password = str_field(root, "password")?;
    log_console(format!(
        "[Cliente #{}] RECOVER_PASSWORD_REQUEST: Email: {} Password: {}",
        session.id, email, password
    ));
    if db::change_password(&session.state.pool, &email, &password).await {
        session.send_message("{\"type\": \"RECOVER_PASSWORD_SUCCESS\"}".to_string());
    } else {
        session.send_message(
            "{\"type\": \"RECOVER_PASSWROD_ERROR\", \"message\": \"El usuario no existe\"}"
                .to_string(),
        );
    }
    Ok(())
}

async fn handle_logout(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let email = str_field(root, "email")?;
    log_console(format!("[Cliente #{}] LOGOUT_REQUEST: Email: {}", session.id, email));
    db::change_is_connected(&session.state.pool, &email, false).await;
    if let Some(user) = db::get_user_by_email(&session.state.pool, &email).await {
        cleanup_temp_conversations(&session.state, user.id_user).await;
    }
    session.send_message("{\"type\": \"LOGOUT_SUCCESS\"}".to_string());
    session.set_email(None);
    session.state.unregister_email(&email, session);
    session.state.broadcast_user_status();
    Ok(())
}

async fn handle_fetch_all_users(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let email = str_field(root, "email")?;
    let users = db::get_all_users_not_email(&session.state.pool, &email).await;
    let response = json!({"type": "UPDATE_USERS_LIST", "users": users});
    session.send_message(response.to_string());
    Ok(())
}

// ------------------------------------------------------------- messages

async fn handle_send_message(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let chat_type = str_field(root, "chat_type")?;
    if chat_type == "TODOS" {
        handle_direct_message(session, root).await
    } else if chat_type == "GROUP" {
        handle_group_message(session, root).await
    } else {
        Ok(())
    }
}

async fn handle_direct_message(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let message = root
        .get("message")
        .ok_or_else(|| "campo 'message' ausente".to_string())?;
    let sender = message
        .get("userSender")
        .ok_or_else(|| "campo 'userSender' ausente".to_string())?;
    let receiver = message
        .get("userReceiver")
        .ok_or_else(|| "campo 'userReceiver' ausente".to_string())?;
    let id_sender = i32_field(sender, "idUser")?;
    let id_receiver = i32_field(receiver, "idUser")?;
    let email_receiver = str_field(receiver, "email")?;
    let text = message.get("text").and_then(Value::as_str).unwrap_or("");

    if text.trim().is_empty() {
        log_console(format!(
            "[SERVER] Mensaje vacío ignorado de User#{}",
            id_sender
        ));
        return Ok(());
    }

    let raw_payload = root.to_string();
    let friends = db::are_friends(&session.state.pool, id_sender, id_receiver).await;
    let access_mode = root
        .get("access_mode")
        .and_then(Value::as_str)
        .unwrap_or("TODOS");
    let persistent = friends && access_mode == "AMIGOS";
    let desired_type = if persistent { "FRIEND" } else { "TEMP" };

    let mut id_conv = db::get_conversation_id_by_users_and_type(
        &session.state.pool,
        id_sender,
        id_receiver,
        desired_type,
    )
    .await;
    if id_conv == -1 {
        id_conv = db::create_direct_conversation(&session.state.pool, desired_type).await;
        db::add_member(&session.state.pool, id_sender, id_conv).await;
        db::add_member(&session.state.pool, id_receiver, id_conv).await;
    }

    if !db::insert_message(&session.state.pool, id_conv, id_sender, text).await {
        log_console(format!(
            "[SERVER] Error persistiendo mensaje directo de User#{}",
            id_sender
        ));
    }
    db::update_last_seen(&session.state.pool, id_conv).await;

    if let Some(target) = session.state.find_by_email(&email_receiver) {
        target.send_message(raw_payload);
        log_console(format!(
            "[SERVER] Mensaje directo de User#{} a User#{}",
            id_sender, id_receiver
        ));
    } else {
        log_console(format!(
            "[SERVER] User#{} OFFLINE; mensaje no entregado en vivo.",
            id_receiver
        ));
    }
    Ok(())
}

async fn handle_group_message(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let id_group = i32_field(root, "group_id")?;
    let sender = root
        .get("sender")
        .ok_or_else(|| "campo 'sender' ausente".to_string())?;
    let id_sender = i32_field(sender, "idUser")?;
    let text = root.get("text").and_then(Value::as_str).unwrap_or("");
    if text.trim().is_empty() {
        return Ok(());
    }

    let id_conv = ensure_group_conversation(&session.state, id_group).await;
    if id_conv == -1 {
        return Ok(());
    }
    if !db::insert_message(&session.state.pool, id_conv, id_sender, text).await {
        log_console(format!(
            "[SERVER] Error persistiendo mensaje de grupo {} de User#{}",
            id_group, id_sender
        ));
    }
    db::update_last_seen(&session.state.pool, id_conv).await;

    let raw = root.to_string();
    for member in db::get_members_by_conversation(&session.state.pool, id_conv).await {
        if member.id_user == id_sender {
            continue;
        }
        if let Some(target) = session.state.find_by_email(&member.email) {
            target.send_message(raw.clone());
        }
    }
    Ok(())
}

// -------------------------------------------------------------- friends

async fn handle_send_friend_request(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let sender_id = i32_field(root, "senderId")?;
    let receiver_email = str_field(root, "receiverEmail")?;

    let Some(receiver) = db::get_user_by_email(&session.state.pool, &receiver_email).await else {
        send_error(session, "FRIEND_REQUEST_ERROR", "El usuario no existe.");
        return Ok(());
    };
    let receiver_id = receiver.id_user;

    if db::are_friends(&session.state.pool, sender_id, receiver_id).await {
        send_error(session, "FRIEND_REQUEST_ERROR", "Este usuario ya es tu amigo.");
        return Ok(());
    }
    if db::request_already_exists(&session.state.pool, sender_id, receiver_id).await {
        send_error(
            session,
            "FRIEND_REQUEST_ERROR",
            "Ya existe una solicitud con este usuario.",
        );
        return Ok(());
    }

    let id_friendship = db::send_friend_request(&session.state.pool, sender_id, receiver_id).await;
    if id_friendship == -1 {
        send_error(
            session,
            "FRIEND_REQUEST_ERROR",
            "No se pudo enviar la solicitud.",
        );
        return Ok(());
    }

    session.send_message(
        json!({"type": "FRIEND_REQUEST_SENT", "message": "Solicitud enviada."}).to_string(),
    );
    session
        .state
        .push_to_user(receiver_id, &json!({"type": "NEW_FRIEND_REQUEST"}).to_string())
        .await;
    session.state.log_event(
        "FRIEND_REQUEST",
        &format!(
            "User#{} envió solicitud a User#{}",
            sender_id, receiver_id
        ),
    );
    Ok(())
}

async fn handle_fetch_friend_requests(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let user_id = i32_field(root, "userId")?;
    let pending = db::get_pending_requests(&session.state.pool, user_id).await;
    let sent = db::get_sent_requests(&session.state.pool, user_id).await;

    let received: Vec<Value> = pending
        .into_iter()
        .map(|fr| json!({"id": fr.id, "sender": fr.sender}))
        .collect();
    let sent_nodes: Vec<Value> = sent
        .into_iter()
        .map(|fr| json!({"id": fr.id, "status": fr.status, "target": fr.target}))
        .collect();

    let response = json!({
        "type": "FRIEND_REQUESTS_LIST",
        "received": received,
        "sent": sent_nodes,
    });
    session.send_message(response.to_string());
    Ok(())
}

async fn handle_respond_friend_request(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let id_friendship = i32_field(root, "idFriendship")?;
    let accept = bool_field(root, "accept")?;
    let users = db::get_users_of_request(&session.state.pool, id_friendship).await;

    if accept {
        db::update_friendship_status(&session.state.pool, id_friendship, "APPROVED").await;
        log_console(format!(
            "[FriendshipDAO] Solicitud {} aceptada.",
            id_friendship
        ));
    } else {
        db::update_friendship_status(&session.state.pool, id_friendship, "DENIED").await;
        log_console(format!(
            "[FriendshipDAO] Solicitud {} denegada.",
            id_friendship
        ));
    }

    session.send_message(json!({"type": "FRIEND_REQUEST_RESPONDED"}).to_string());

    if let Some((u1, u2)) = users {
        let update = json!({"type": "FRIENDS_LIST_UPDATED"}).to_string();
        session.state.push_to_user(u1, &update).await;
        session.state.push_to_user(u2, &update).await;
    }
    session.state.log_event(
        "FRIEND_RESPONSE",
        &format!(
            "Solicitud {} {}",
            id_friendship,
            if accept { "aceptada" } else { "rechazada" }
        ),
    );
    Ok(())
}

async fn handle_fetch_friends(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let user_id = i32_field(root, "userId")?;
    let friends = db::get_friends_by_user(&session.state.pool, user_id).await;
    session.send_message(json!({"type": "FRIENDS_LIST", "friends": friends}).to_string());
    Ok(())
}

// ------------------------------------------------------- conversation history

async fn handle_fetch_conversation_history(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let user_id = i32_field(root, "userId")?;
    let other_user_id = i32_field(root, "otherUserId")?;
    let access_mode = root
        .get("access_mode")
        .and_then(Value::as_str)
        .unwrap_or("TODOS");
    let persistent = access_mode == "AMIGOS"
        && db::are_friends(&session.state.pool, user_id, other_user_id).await;
    let desired_type = if persistent { "FRIEND" } else { "TEMP" };

    let mut messages = Vec::new();
    let id_conv = db::get_conversation_id_by_users_and_type(
        &session.state.pool,
        user_id,
        other_user_id,
        desired_type,
    )
    .await;
    if id_conv != -1 {
        let self_user = db::get_user_by_id(&session.state.pool, user_id).await;
        let other_user = db::get_user_by_id(&session.state.pool, other_user_id).await;
        for msg in db::get_messages_by_conversation(&session.state.pool, id_conv).await {
            let name = if msg.id_sender == user_id {
                self_user
                    .as_ref()
                    .map(|u| u.name.clone())
                    .unwrap_or_default()
            } else {
                other_user
                    .as_ref()
                    .map(|u| u.name.clone())
                    .unwrap_or_default()
            };
            messages.push(json!({
                "idSender": msg.id_sender,
                "senderName": name,
                "content": msg.content,
                "sentDate": msg.sent_date,
            }));
        }
    }

    let response = json!({
        "type": "CONVERSATION_HISTORY",
        "otherUserId": other_user_id,
        "messages": messages,
    });
    session.send_message(response.to_string());
    Ok(())
}

// ------------------------------------------------------------------ groups

async fn notify_group_conversation(state: &Arc<AppState>, id_group: i32, event_type: &str) {
    let id_conv = db::get_conversation_id_by_group(&state.pool, id_group).await;
    if id_conv == -1 {
        return;
    }
    let payload = json!({"type": event_type, "group_id": id_group}).to_string();
    for member in db::get_members_by_conversation(&state.pool, id_conv).await {
        if let Some(target) = state.find_by_email(&member.email) {
            target.send_message(payload.clone());
        }
    }
}

async fn delete_group_and_notify(state: &Arc<AppState>, id_group: i32) {
    let to_notify = db::get_invited_user_ids(&state.pool, id_group).await;
    let owner_id = db::get_owner_id(&state.pool, id_group).await;
    let id_conv = db::get_conversation_id_by_group(&state.pool, id_group).await;
    if id_conv != -1 {
        db::delete_conversation(&state.pool, id_conv).await;
    }
    db::delete_invitations_by_group(&state.pool, id_group).await;
    db::delete_group(&state.pool, id_group).await;

    let payload = json!({"type": "GROUP_DELETED", "group_id": id_group}).to_string();
    for uid in to_notify {
        state.push_to_user(uid, &payload).await;
    }
    if owner_id != -1 {
        state.push_to_user(owner_id, &payload).await;
    }
}

async fn evaluate_group_permanence(state: &Arc<AppState>, id_group: i32) -> bool {
    if !db::group_exists(&state.pool, id_group).await {
        return true;
    }
    let approved = db::count_approved_members(&state.pool, id_group).await;
    let pending = db::count_pending_invitations(&state.pool, id_group).await;
    if approved + pending < 3 {
        delete_group_and_notify(state, id_group).await;
        state.log_event(
            "GROUP_DELETED",
            &format!(
                "Grupo {} eliminado por regla de permanencia (<3 miembros).",
                id_group
            ),
        );
        return true;
    }
    false
}

async fn ensure_group_conversation(state: &Arc<AppState>, id_group: i32) -> i32 {
    let mut id_conv = db::get_conversation_id_by_group(&state.pool, id_group).await;
    if id_conv == -1 {
        id_conv = db::create_group_conversation(&state.pool, id_group).await;
        if id_conv == -1 {
            return -1;
        }
    }
    let owner_id = db::get_owner_id(&state.pool, id_group).await;
    if owner_id != -1 {
        db::add_member(&state.pool, owner_id, id_conv).await;
    }
    for invitation in db::get_invitations_by_group(&state.pool, id_group).await {
        if invitation.status == "APPROVED" {
            db::add_member(&state.pool, invitation.invited.id_user, id_conv).await;
        }
    }
    id_conv
}

async fn handle_create_group(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let owner_id = i32_field(root, "ownerId")?;
    let title = str_field(root, "title")?;
    if title.trim().is_empty() {
        send_error(
            session,
            "GROUP_ERROR",
            "El nombre del grupo no puede estar vacío.",
        );
        return Ok(());
    }

    let id_group = db::create_group(&session.state.pool, &title, owner_id).await;
    if id_group == -1 {
        send_error(session, "GROUP_ERROR", "No se pudo crear el grupo.");
        return Ok(());
    }
    let id_conv = db::create_group_conversation(&session.state.pool, id_group).await;
    db::add_member(&session.state.pool, owner_id, id_conv).await;

    if let Some(emails) = root.get("invitedEmails").and_then(Value::as_array) {
        for email_node in emails {
            let Some(email) = email_node.as_str() else { continue };
            if let Some(invited) = db::get_user_by_email(&session.state.pool, email).await {
                db::invite(&session.state.pool, id_group, invited.id_user).await;
                session
                    .state
                    .push_to_user(
                        invited.id_user,
                        &json!({"type": "GROUP_INVITATION_RECEIVED"}).to_string(),
                    )
                    .await;
            }
        }
    }

    session.send_message(
        json!({"type": "GROUP_CREATED", "group_id": id_group, "title": title}).to_string(),
    );
    session.state.log_event(
        "GROUP_CREATED",
        &format!("User#{} creó grupo {} ({})", owner_id, id_group, title),
    );
    Ok(())
}

async fn handle_invite_to_group(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let id_group = i32_field(root, "groupId")?;
    let invited_email = str_field(root, "invitedEmail")?;

    let Some(invited) = db::get_user_by_email(&session.state.pool, &invited_email).await else {
        send_error(session, "GROUP_ERROR", "El usuario a invitar no existe.");
        return Ok(());
    };
    let id_inv = db::invite(&session.state.pool, id_group, invited.id_user).await;
    if id_inv == -1 {
        send_error(session, "GROUP_ERROR", "El usuario ya fue invitado.");
        return Ok(());
    }

    session
        .state
        .push_to_user(
            invited.id_user,
            &json!({"type": "GROUP_INVITATION_RECEIVED"}).to_string(),
        )
        .await;
    session.send_message(json!({"type": "GROUP_INVITE_SENT"}).to_string());
    session.state.log_event(
        "GROUP_INVITE",
        &format!("Invitación a grupo {} para {}", id_group, invited_email),
    );
    Ok(())
}

async fn handle_fetch_group_invitations(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let user_id = i32_field(root, "userId")?;
    let invitations = db::get_pending_invitations_by_user(&session.state.pool, user_id).await;
    let arr: Vec<Value> = invitations
        .into_iter()
        .map(|gi| {
            json!({
                "id": gi.id,
                "group": {"id": gi.group_id, "title": gi.group_title},
                "owner": gi.owner,
            })
        })
        .collect();
    session.send_message(
        json!({"type": "GROUP_INVITATIONS_LIST", "invitations": arr}).to_string(),
    );
    Ok(())
}

async fn handle_respond_group_invitation(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let id_invitation = i32_field(root, "idInvitation")?;
    let accept = bool_field(root, "accept")?;
    let Some((id_group, id_invited)) =
        db::get_invitation_target(&session.state.pool, id_invitation).await
    else {
        send_error(session, "GROUP_ERROR", "La invitación no existe.");
        return Ok(());
    };

    if accept {
        db::update_invitation_status(&session.state.pool, id_invitation, "APPROVED").await;
        let id_conv = ensure_group_conversation(&session.state, id_group).await;
        if id_conv != -1 {
            db::add_member(&session.state.pool, id_invited, id_conv).await;
        }
    } else {
        db::update_invitation_status(&session.state.pool, id_invitation, "DENIED").await;
    }

    session.send_message(json!({"type": "GROUP_INVITATION_RESPONDED"}).to_string());
    let deleted = evaluate_group_permanence(&session.state, id_group).await;
    if !deleted {
        notify_group_conversation(&session.state, id_group, "GROUPS_LIST_UPDATED").await;
        notify_group_conversation(&session.state, id_group, "GROUP_MEMBERS_UPDATED").await;
    }
    session.state.log_event(
        "GROUP_INV_RESPONSE",
        &format!(
            "Invitación {} {}",
            id_invitation,
            if accept { "aceptada" } else { "rechazada" }
        ),
    );
    Ok(())
}

async fn handle_fetch_groups(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let user_id = i32_field(root, "userId")?;
    let groups = db::get_groups_by_user(&session.state.pool, user_id).await;
    let arr: Vec<Value> = groups
        .into_iter()
        .map(|g| json!({"id": g.id, "title": g.title}))
        .collect();
    session.send_message(json!({"type": "GROUPS_LIST", "groups": arr}).to_string());
    Ok(())
}

async fn handle_fetch_group_members(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let id_group = i32_field(root, "groupId")?;
    let invitations = db::get_invitations_by_group(&session.state.pool, id_group).await;
    let arr: Vec<Value> = invitations
        .into_iter()
        .map(|gi| json!({"status": gi.status, "invited": gi.invited}))
        .collect();
    let owner_id = db::get_owner_id(&session.state.pool, id_group).await;
    let response = json!({
        "type": "GROUP_MEMBERS",
        "group_id": id_group,
        "owner_id": owner_id,
        "invitations": arr,
    });
    session.send_message(response.to_string());
    Ok(())
}

async fn handle_leave_group(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let id_group = i32_field(root, "groupId")?;
    let user_id = i32_field(root, "userId")?;

    if !db::group_exists(&session.state.pool, id_group).await {
        return Ok(());
    }
    if db::is_group_owner(&session.state.pool, id_group, user_id).await {
        delete_group_and_notify(&session.state, id_group).await;
        session.state.log_event(
            "GROUP_LEFT",
            &format!(
                "Creador User#{} abandonó y eliminó grupo {}",
                user_id, id_group
            ),
        );
        return Ok(());
    }

    let id_conv = db::get_conversation_id_by_group(&session.state.pool, id_group).await;
    if id_conv != -1 {
        db::remove_member(&session.state.pool, user_id, id_conv).await;
    }
    db::remove_invitation(&session.state.pool, id_group, user_id).await;

    session
        .send_message(json!({"type": "GROUP_LEFT_OK", "group_id": id_group}).to_string());
    let deleted = evaluate_group_permanence(&session.state, id_group).await;
    if !deleted {
        notify_group_conversation(&session.state, id_group, "GROUP_MEMBERS_UPDATED").await;
    }
    session.state.log_event(
        "GROUP_LEFT",
        &format!("User#{} abandonó grupo {}", user_id, id_group),
    );
    Ok(())
}

async fn handle_delete_group(session: &Arc<ClientSession>, root: &Value) -> Result<(), String> {
    let id_group = i32_field(root, "groupId")?;
    let user_id = i32_field(root, "userId")?;
    if !db::is_group_owner(&session.state.pool, id_group, user_id).await {
        send_error(
            session,
            "GROUP_ERROR",
            "Solo el creador puede eliminar el grupo.",
        );
        return Ok(());
    }
    delete_group_and_notify(&session.state, id_group).await;
    session.state.log_event(
        "GROUP_DELETED",
        &format!("Creador User#{} eliminó grupo {}", user_id, id_group),
    );
    Ok(())
}

async fn handle_fetch_group_history(
    session: &Arc<ClientSession>,
    root: &Value,
) -> Result<(), String> {
    let id_group = i32_field(root, "groupId")?;
    let mut messages = Vec::new();
    let id_conv = db::get_conversation_id_by_group(&session.state.pool, id_group).await;
    if id_conv != -1 {
        let mut names: HashMap<i32, String> = HashMap::new();
        for member in db::get_members_by_conversation(&session.state.pool, id_conv).await {
            names.insert(member.id_user, member.name);
        }
        for msg in db::get_messages_by_conversation(&session.state.pool, id_conv).await {
            let name = match names.get(&msg.id_sender) {
                Some(name) => name.clone(),
                None => {
                    let name = db::get_user_by_id(&session.state.pool, msg.id_sender)
                        .await
                        .map(|u| u.name)
                        .unwrap_or_default();
                    names.insert(msg.id_sender, name.clone());
                    name
                }
            };
            messages.push(json!({
                "idSender": msg.id_sender,
                "senderName": name,
                "content": msg.content,
                "sentDate": msg.sent_date,
            }));
        }
    }
    let response = json!({
        "type": "GROUP_HISTORY",
        "group_id": id_group,
        "messages": messages,
    });
    session.send_message(response.to_string());
    Ok(())
}

pub async fn cleanup_temp_conversations(state: &Arc<AppState>, user_id: i32) {
    let conversations =
        db::get_direct_conversations_by_user_and_type(&state.pool, user_id, "TEMP").await;
    for id_conv in conversations {
        for member in db::get_members_by_conversation(&state.pool, id_conv).await {
            if member.id_user == user_id {
                continue;
            }
            if let Some(target) = state.find_by_email(&member.email) {
                target.send_message(
                    json!({
                        "type": "DELETE_CHAT",
                        "otherUserId": user_id,
                        "access_mode": "TODOS",
                    })
                    .to_string(),
                );
            }
        }
        db::delete_conversation(&state.pool, id_conv).await;
    }
}
