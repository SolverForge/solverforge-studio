//! The conversation pane: a list model of turns fed by one gateway
//! connection on a worker thread. Sessions, models and approvals belong to
//! the Hermes gateway; this object only shows them and forwards input.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(bool, pi)]
        #[qproperty(bool, modeling)]
        #[qproperty(QString, backend_state, cxx_name = "backendState")]
        #[qproperty(QString, backend_detail, cxx_name = "backendDetail")]
        #[qproperty(QString, working_folder, cxx_name = "workingFolder")]
        #[qproperty(QString, approval_mode, cxx_name = "approvalMode")]
        #[qproperty(QString, binding_id, cxx_name = "bindingId")]
        #[qproperty(bool, busy)]
        #[qproperty(QString, pending_approval, cxx_name = "pendingApproval")]
        /// The agent's open question as JSON `{question, choices, multi}`, or empty.
        #[qproperty(QString, question)]
        #[qproperty(QString, title)]
        #[qproperty(QString, model)]
        /// Skill names the backend advertises, as a JSON array.
        #[qproperty(QString, skills)]
        /// Queue rows use `id` for cancellation and optional `input_id` for delivery.
        #[qproperty(QString, queue)]
        /// The model catalog as JSON `{providers: [{slug, name, models, is_current}]}`.
        #[qproperty(QString, models, cxx_name = "models")]
        #[qproperty(QString, model_warning, cxx_name = "modelWarning")]
        #[qproperty(QString, history)]
        #[qproperty(QString, usage)]
        /// The backend's `display.busy_input_mode`: what text typed during a
        /// turn does (`interrupt`, `steer` or `queue`).
        #[qproperty(QString, busy_input_mode, cxx_name = "busyInputMode")]
        #[namespace = "studio"]
        type Conversation = super::ConversationRust;
    }

    unsafe extern "RustQt" {
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &Conversation, parent: &QModelIndex) -> i32;

        #[cxx_override]
        fn data(self: &Conversation, index: &QModelIndex, role: i32) -> QVariant;

        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &Conversation) -> QHash_i32_QByteArray;

        #[inherit]
        fn index(self: &Conversation, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;

        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(
            self: Pin<&mut Conversation>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );

        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut Conversation>);

        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut Conversation>);

        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut Conversation>);

        #[inherit]
        #[qsignal]
        #[cxx_name = "dataChanged"]
        fn data_changed(
            self: Pin<&mut Conversation>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    extern "RustQt" {
        #[qinvokable]
        #[cxx_name = "readDraft"]
        fn read_draft(self: &Conversation) -> QString;
        #[qinvokable]
        #[cxx_name = "saveDraft"]
        fn save_draft(
            self: Pin<&mut Conversation>,
            text: &QString,
            files: &QString,
            recovery: &QString,
        );
        #[qsignal]
        #[cxx_name = "deliveryFailed"]
        fn delivery_failed(self: Pin<&mut Conversation>, record: QString);
        #[qsignal]
        #[cxx_name = "approvalSaved"]
        fn approval_saved(self: Pin<&mut Conversation>, error: QString);
        #[qinvokable]
        #[cxx_name = "chooseApproval"]
        fn choose_approval(
            self: Pin<&mut Conversation>,
            expected: &QString,
            mode: &QString,
        ) -> bool;
        #[qinvokable]
        #[cxx_name = "historyAction"]
        fn history_action(
            self: Pin<&mut Conversation>,
            action: &QString,
            target: &QString,
            text: &QString,
        );

        #[qsignal]
        fn branched(self: Pin<&mut Conversation>, binding: QString);

        /// Attach to the gateway and open (or resume) this project's conversation.
        #[qinvokable]
        #[cxx_name = "connectBackend"]
        fn connect_backend(
            self: Pin<&mut Conversation>,
            data_dir: &QString,
            project_id: &QString,
            session_folder: &QString,
            binding: &QString,
            host: &QString,
            fresh: bool,
        );

        #[qinvokable]
        fn send(self: Pin<&mut Conversation>, text: &QString);

        /// Send text plus local file attachments (JSON array of paths).
        #[qinvokable]
        #[cxx_name = "sendWithAttachments"]
        fn send_with_attachments(
            self: Pin<&mut Conversation>,
            text: &QString,
            attachments: &QString,
        );

        /// What sending `text` does now: `send`, `answer`, `redirect`,
        /// `steer`, `queue` or `stop`.
        #[qinvokable]
        #[cxx_name = "sendAction"]
        fn send_action(self: &Conversation, text: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "messageBlocks"]
        fn message_blocks(self: &Conversation, source: &QString) -> QString;

        /// Answer the pending approval: `once` or `deny`.
        #[qinvokable]
        fn respond(self: Pin<&mut Conversation>, choice: &QString);

        /// Answer the agent's open question.
        #[qinvokable]
        fn answer(self: Pin<&mut Conversation>, text: &QString);

        /// Stop the running turn.
        #[qinvokable]
        fn stop(self: Pin<&mut Conversation>);

        #[qinvokable]
        fn rename(self: Pin<&mut Conversation>, title: &QString);

        /// Follow a confirmed folder refresh, never an arbitrary service head.
        #[qinvokable]
        #[cxx_name = "advanceProject"]
        fn advance_project(self: Pin<&mut Conversation>, previous: &QString, revision: &QString);

        /// Release the input a Stop held, so the FIFO runs.
        #[qinvokable]
        #[cxx_name = "resumeQueue"]
        fn resume_queue(self: Pin<&mut Conversation>);

        /// Withdraw one queued submission by admission id.
        #[qinvokable]
        #[cxx_name = "cancelQueued"]
        fn cancel_queued(self: Pin<&mut Conversation>, admission: &QString);

        #[qinvokable]
        #[cxx_name = "answerModelWarning"]
        fn answer_model_warning(self: Pin<&mut Conversation>, accept: bool);

        /// Pick a model for this session only.
        #[qinvokable]
        #[cxx_name = "pickModel"]
        fn pick_model(self: Pin<&mut Conversation>, provider: &QString, model: &QString);

        #[qinvokable]
        #[cxx_name = "disconnectBackend"]
        fn disconnect_backend(self: Pin<&mut Conversation>);
    }

    impl cxx_qt::Threading for Conversation {}
}

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};
use serde_json::{Value, json};
use std::path::PathBuf;
#[cfg(not(target_os = "emscripten"))]
use std::sync::mpsc;
#[cfg(not(target_os = "emscripten"))]
use std::time::Duration;
#[cfg(not(target_os = "emscripten"))]
use studio_agent::{Admission, AgentError, Fences, Gateway, SessionEvent, undelivered_correction};

#[cfg(target_os = "emscripten")]
mod browser;
#[path = "pi_chat.rs"]
mod pi_chat;

const ROLE_KIND: i32 = 0x0101;
const ROLE_TEXT: i32 = 0x0102;
const ROLE_STREAMING: i32 = 0x0103;
const ROLE_TOOL_ID: i32 = 0x0104;
const ROLE_STATUS: i32 = 0x0105;
const ROLE_FILES: i32 = 0x0106;

#[derive(Clone)]
pub struct Row {
    /// `user`, `assistant`, `tool`, `reasoning` or `notice`.
    kind: String,
    text: String,
    streaming: bool,
    /// The tool call this row follows, for `tool.*` events to update it.
    id: String,
    /// A tool row's phase: `running`, `failed` or `done`.
    status: String,
    /// Names a user row sent with attachments.
    files: Vec<String>,
}

impl Row {
    fn new(kind: &str, text: impl Into<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            text: text.into(),
            streaming: false,
            id: String::new(),
            status: String::new(),
            files: Vec::new(),
        }
    }

    fn streaming(kind: &str) -> Self {
        let mut row = Self::new(kind, "");
        row.streaming = true;
        row
    }
}

#[derive(Default)]
pub struct ConversationRust {
    pi: bool,
    modeling: bool,
    rows: Vec<Row>,
    backend_state: QString,
    backend_detail: QString,
    working_folder: QString,
    approval_mode: QString,
    binding_id: QString,
    busy: bool,
    pending_approval: QString,
    question: QString,
    approval_prompt: Option<Value>,
    clarify_prompt: Option<Value>,
    title: QString,
    model: QString,
    skills: QString,
    busy_input_mode: QString,
    queue: QString,
    models: QString,
    model_warning: QString,
    history: QString,
    usage: QString,
    guarded_pick: Option<Value>,
    drafts: PathBuf,
    #[cfg(not(target_os = "emscripten"))]
    commands: Option<mpsc::Sender<Command>>,
    #[cfg(target_os = "emscripten")]
    commands: Option<browser::Sender>,
    generation: u64,
    /// Turns this conversation has started, as the UI saw them.
    turns: u64,
    /// The optimistic stop that still owns the pane: the row it sealed,
    /// whether it streamed, and the turn count at the click.
    stop_attempt: Option<(usize, bool, u64)>,
}

enum Command {
    Send {
        text: String,
        submission_id: String,
        attachments: Vec<String>,
    },
    /// Text typed during a turn, delivered to that turn.
    Correct {
        text: String,
        submission_id: String,
        steer: bool,
    },
    Respond {
        displayed: Value,
        response: String,
    },
    Stop,
    Approvals {
        expected: String,
        mode: String,
    },
    Rename {
        title: String,
    },
    AdvanceProject(String, String),
    /// Release the input a Stop held.
    ResumeQueue,
    /// Withdraw one queued admission.
    CancelQueued {
        admission: String,
    },
    /// A model pick from the composer bar.
    SetModel(Value),
    History(String, String, String),
    Disconnect,
}

#[cfg(not(target_os = "emscripten"))]
fn stage_images(
    gateway: &mut Gateway,
    sid: &str,
    files: &[String],
) -> Result<Vec<(String, String)>, AgentError> {
    map_images(files, |bytes| gateway.stage_image(sid, bytes))
}
#[cfg(not(target_os = "emscripten"))]
fn map_images<T>(
    files: &[String],
    mut encode: impl FnMut(&[u8]) -> Result<T, AgentError>,
) -> Result<Vec<T>, AgentError> {
    use std::io::Read;
    if files.len() > 10 {
        return Err(AgentError::Protocol("Attach up to ten images.".into()));
    }
    files
        .iter()
        .map(|name| {
            let mut bytes = Vec::new();
            let file = std::fs::File::open(name)
                .map_err(|e| AgentError::Protocol(format!("Cannot open attachment: {e}")))?;
            if !file.metadata().is_ok_and(|m| m.is_file()) {
                return Err(AgentError::Protocol("Select a regular image file.".into()));
            }
            const LIMIT: u64 = 20 * 1024 * 1024;
            file.take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| AgentError::Protocol(format!("Cannot read image: {e}")))?;
            if bytes.len() as u64 > LIMIT {
                return Err(AgentError::Protocol("Image exceeds 20 MiB.".into()));
            }
            encode(&bytes)
        })
        .collect()
}

/// What sending does, by the same rules as the Hermes desktop composer: an
/// open question takes the text as its answer; during a turn, empty input
/// stops it, a slash command or input while the turn waits on the user
/// queues, and other text follows the backend's busy-input policy.
fn send_action(busy: bool, waiting: bool, question: bool, mode: &str, text: &str) -> &'static str {
    let text = text.trim();
    if question {
        return "answer";
    }
    if !busy {
        return "send";
    }
    if text.is_empty() {
        return "stop";
    }
    if waiting || text.starts_with('/') {
        return "queue";
    }
    match busy_mode(mode) {
        "steer" => "steer",
        "queue" => "queue",
        _ => "redirect",
    }
}

/// `display.busy_input_mode` as the backend normalises it.
fn busy_mode(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().as_str() {
        "steer" => "steer",
        "queue" => "queue",
        _ => "interrupt",
    }
}

/// Whether a refused Stop may still undo its optimistic stopped state:
/// nothing settled or started since (the turn count is unchanged) and no
/// newer send made the pane busy again.
fn stop_owns(busy: bool, turns: u64, attempt_turns: u64) -> bool {
    !busy && turns == attempt_turns
}

impl qobject::Conversation {
    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = usize::try_from(index.row())
            .ok()
            .and_then(|i| self.rows.get(i))
        else {
            return QVariant::default();
        };
        match role {
            ROLE_KIND => QVariant::from(&QString::from(row.kind.as_str())),
            ROLE_TEXT => QVariant::from(&QString::from(row.text.as_str())),
            ROLE_STREAMING => QVariant::from(&row.streaming),
            ROLE_TOOL_ID => QVariant::from(&QString::from(row.id.as_str())),
            ROLE_STATUS => QVariant::from(&QString::from(row.status.as_str())),
            ROLE_FILES => QVariant::from(&QString::from(row.files.join("\u{1f}"))),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        roles.insert(ROLE_KIND, QByteArray::from("kind"));
        roles.insert(ROLE_TEXT, QByteArray::from("text"));
        roles.insert(ROLE_STREAMING, QByteArray::from("streaming"));
        roles.insert(ROLE_TOOL_ID, QByteArray::from("toolId"));
        roles.insert(ROLE_STATUS, QByteArray::from("status"));
        roles.insert(ROLE_FILES, QByteArray::from("files"));
        roles
    }

    fn push(mut self: Pin<&mut Self>, row: Row) {
        let at = self.rows.len() as i32;
        unsafe {
            self.as_mut()
                .begin_insert_rows(&QModelIndex::default(), at, at);
        }
        self.as_mut().rust_mut().rows.push(row);
        unsafe {
            self.end_insert_rows();
        }
    }

    fn replace_rows(mut self: Pin<&mut Self>, rows: Vec<Row>) {
        unsafe {
            self.as_mut().begin_reset_model();
        }
        self.as_mut().rust_mut().rows = rows;
        unsafe {
            self.end_reset_model();
        }
    }

    fn update_last(mut self: Pin<&mut Self>, edit: impl FnOnce(&mut Row)) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        edit(&mut self.as_mut().rust_mut().rows[last]);
        let index = self.index(last as i32, 0, &QModelIndex::default());
        let mut roles = QList::<i32>::default();
        for role in [ROLE_TEXT, ROLE_STREAMING, ROLE_STATUS] {
            roles.append(role);
        }
        self.data_changed(&index, &index, &roles);
    }

    /// Edit the newest row that satisfies `want`, if any.
    fn update_where(
        mut self: Pin<&mut Self>,
        want: impl Fn(&Row) -> bool,
        edit: impl FnOnce(&mut Row),
    ) {
        let Some(at) = self.rows.iter().rposition(want) else {
            return;
        };
        edit(&mut self.as_mut().rust_mut().rows[at]);
        let index = self.index(at as i32, 0, &QModelIndex::default());
        let mut roles = QList::<i32>::default();
        for role in [ROLE_TEXT, ROLE_STATUS] {
            roles.append(role);
        }
        self.data_changed(&index, &index, &roles);
    }

    fn notice(self: Pin<&mut Self>, text: String) {
        self.push(Row::new("notice", text));
    }

    #[cfg(not(target_os = "emscripten"))]
    pub fn connect_backend(
        mut self: Pin<&mut Self>,
        data_dir: &QString,
        project_id: &QString,
        session_folder: &QString,
        binding: &QString,
        host: &QString,
        fresh: bool,
    ) {
        if self.commands.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.as_mut().rust_mut().drafts = PathBuf::from(data_dir.to_string()).join("drafts");
        self.as_mut().rust_mut().commands = Some(tx);
        // A selected Studio request owns its local draft even when the gateway
        // is offline. project_session still checks the profile before resume.
        if !binding.is_empty() {
            self.as_mut().set_binding_id(binding.clone());
        }
        self.as_mut().set_backend_state(QString::from("connecting"));
        self.as_mut().set_working_folder(QString::default());
        self.as_mut().set_backend_detail(QString::default());
        let thread = Thread {
            handle: self.qt_thread(),
            generation: self.generation,
        };
        let pi = self.pi;
        let link = Link {
            modeling: self.modeling,
            data: PathBuf::from(data_dir.to_string()),
            project: project_id.to_string(),
            cwd: PathBuf::from(session_folder.to_string()),
            revision: None,
            binding: binding.to_string(),
            address: host.to_string(),
            fresh,
        };
        std::thread::spawn(move || {
            let outcome = if pi {
                pi_chat::run(&thread, &rx, link)
            } else {
                run(&thread, &rx, link)
            };
            post(&thread, move |mut conv| {
                conv.as_mut().rust_mut().commands = None;
                conv.as_mut().set_busy(false);
                conv.as_mut().show_prompts(None, None);
                match outcome {
                    Ok(()) => conv.set_backend_state(QString::from("offline")),
                    Err(err) => {
                        conv.as_mut()
                            .set_backend_detail(QString::from(err.to_string().as_str()));
                        conv.set_backend_state(QString::from(match err.code() {
                            "gateway_refused" | "hermes_unavailable" => "unavailable",
                            _ => "disconnected",
                        }));
                    }
                }
            });
        });
    }

    fn draft_path(&self) -> Option<PathBuf> {
        let id = self.binding_id.to_string();
        (id.starts_with("studio-")
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .then(|| self.drafts.join(format!("{id}.json")))
    }

    pub fn read_draft(&self) -> QString {
        let value = self
            .draft_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or_default();
        QString::from(value.to_string().as_str())
    }

    pub fn save_draft(self: Pin<&mut Self>, text: &QString, files: &QString, recovery: &QString) {
        let Some(path) = self.draft_path() else {
            return;
        };
        let files = serde_json::from_str::<Vec<String>>(&files.to_string()).unwrap_or_default();
        let recovery =
            serde_json::from_str::<Vec<Value>>(&recovery.to_string()).unwrap_or_default();
        let saved = (|| -> std::io::Result<()> {
            if text.is_empty() && files.is_empty() && recovery.is_empty() {
                if path.try_exists()? {
                    std::fs::remove_file(path)?;
                }
                return Ok(());
            }
            std::fs::create_dir_all(&self.drafts)?;
            let tmp = path.with_extension(format!("{}.tmp", studio_project::RequestId::generate()));
            let mut options = std::fs::File::options();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.write(true).create_new(true).open(&tmp)?;
            serde_json::to_writer(
                file,
                &json!({"text":text.to_string(),"files":files,"recovery":recovery}),
            )?;
            std::fs::rename(tmp, path)
        })();
        if let Err(e) = saved {
            self.notice(format!("Could not save draft: {e}"));
        }
    }

    pub fn history_action(
        mut self: Pin<&mut Self>,
        action: &QString,
        target: &QString,
        text: &QString,
    ) {
        if self.busy || self.backend_state.to_string() != "ready" {
            return;
        }
        if let Some(tx) = &self.commands
            && tx
                .send(Command::History(
                    action.to_string(),
                    target.to_string(),
                    text.to_string(),
                ))
                .is_ok()
        {
            self.as_mut().set_history(QString::default());
            self.set_busy(true);
        }
    }

    pub fn send(self: Pin<&mut Self>, text: &QString) {
        self.send_with_attachments(text, &QString::from("[]"));
    }

    pub fn send_with_attachments(mut self: Pin<&mut Self>, text: &QString, attachments: &QString) {
        let text = text.to_string().trim().to_owned();
        let files: Vec<String> =
            serde_json::from_str::<Vec<String>>(&attachments.to_string()).unwrap_or_default();
        // The gateway carries attachments only into a fresh turn, never into
        // a correction of the running one, so attached sends queue.
        let has_files = !files.is_empty();
        if text.is_empty() && !has_files {
            return;
        }
        let Some(commands) = self.commands.clone() else {
            return;
        };
        let submission_id = format!("studio-{}", studio_project::RequestId::generate());
        let waiting = !self.pending_approval.is_empty() || !self.question.is_empty();
        let mut action = send_action(
            self.busy,
            waiting,
            false,
            &self.busy_input_mode.to_string(),
            &text,
        );
        if has_files && matches!(action, "redirect" | "steer") {
            action = "queue";
        }

        if matches!(action, "redirect" | "steer") {
            // The turn shows the correction once the owner takes it.
            let _ = commands.send(Command::Correct {
                text,
                submission_id,
                steer: action == "steer",
            });
            return;
        }
        if commands
            .send(Command::Send {
                text,
                submission_id,
                attachments: files,
            })
            .is_ok()
        {
            self.as_mut().set_busy(true);
        }
    }

    pub fn send_action(&self, text: &QString) -> QString {
        QString::from(send_action(
            self.busy,
            !self.pending_approval.is_empty() || !self.question.is_empty(),
            !self.question.is_empty(),
            &self.busy_input_mode.to_string(),
            &text.to_string(),
        ))
    }

    fn show_prompts(mut self: Pin<&mut Self>, approval: Option<Value>, clarify: Option<Value>) {
        let label = approval.as_ref().map(approval_text).unwrap_or_default();
        let question = clarify.as_ref().map(question_json).unwrap_or_default();
        self.as_mut().rust_mut().approval_prompt = approval;
        self.as_mut().rust_mut().clarify_prompt = clarify;
        self.as_mut()
            .set_pending_approval(QString::from(label.as_str()));
        self.set_question(QString::from(question.as_str()));
    }

    pub fn respond(mut self: Pin<&mut Self>, choice: &QString) {
        let choice = choice.to_string();
        if !matches!(choice.as_str(), "once" | "deny") || self.pending_approval.is_empty() {
            return;
        }
        if self.backend_state.to_string() == "ready"
            && let Some(displayed) = self.as_mut().rust_mut().approval_prompt.take()
            && let Some(commands) = &self.commands
            && commands
                .send(Command::Respond {
                    displayed,
                    response: choice,
                })
                .is_ok()
        {
            self.as_mut().set_pending_approval(QString::default());
        }
    }

    pub fn answer(mut self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        if self.question.is_empty() {
            return;
        }
        if self.backend_state.to_string() == "ready"
            && let Some(displayed) = self.as_mut().rust_mut().clarify_prompt.take()
            && let Some(commands) = &self.commands
            && commands
                .send(Command::Respond {
                    displayed,
                    response: text,
                })
                .is_ok()
        {
            self.as_mut().set_question(QString::default());
        }
    }

    #[cfg(not(target_os = "emscripten"))]
    fn confirmed_answer(mut self: Pin<&mut Self>, text: String) {
        if !text.is_empty() {
            // The reply so far stops streaming; the turn continues below it.
            if self
                .rows
                .last()
                .is_some_and(|r| r.kind == "assistant" && r.streaming)
            {
                if self.rows.last().is_some_and(|r| r.text.is_empty()) {
                    let mut rows = std::mem::take(&mut self.as_mut().rust_mut().rows);
                    rows.pop();
                    self.as_mut().replace_rows(rows);
                } else {
                    self.as_mut().update_last(|row| row.streaming = false);
                }
            }
            self.push(Row::new("user", text));
        }
    }

    pub fn stop(mut self: Pin<&mut Self>) {
        // Read the turn as stopped at once: the owner's wind-down can lag.
        if self.busy {
            let turns = self.turns;
            let row = self.rows.len().saturating_sub(1);
            let streaming = self
                .rows
                .get(row)
                .is_some_and(|r| r.kind == "assistant" && r.streaming);
            self.as_mut().rust_mut().stop_attempt = Some((row, streaming, turns));
            self.as_mut().set_busy(false);
            if streaming {
                self.as_mut().update_last(|row| row.streaming = false);
            }
        }
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::Stop);
        }
    }

    /// The gateway answered the Stop. An accepted one stays stopped until the
    /// turn settles; a refused one rolls back while it still owns the pane,
    /// so a Stop that lost a race cannot leave the chat falsely idle — and
    /// clicking Stop again targets the same still-running turn.
    fn finish_stop(mut self: Pin<&mut Self>, stopped: bool, message: String) {
        let attempt = self.as_mut().rust_mut().stop_attempt.take();
        if stopped {
            return;
        }
        match attempt {
            Some((row, streaming, turns)) if stop_owns(self.busy, self.turns, turns) => {
                self.as_mut().set_busy(true);
                if streaming
                    && self
                        .rows
                        .get(row)
                        .is_some_and(|r| r.kind == "assistant" && !r.streaming)
                {
                    self.as_mut().update_last(|r| r.streaming = true);
                }
                self.notice(message);
            }
            _ => self.notice(message),
        }
    }

    pub fn rename(self: Pin<&mut Self>, title: &QString) {
        let title = title.to_string().trim().to_owned();
        if let Some(commands) = &self.commands
            && !title.is_empty()
        {
            let _ = commands.send(Command::Rename { title });
        }
    }

    pub fn message_blocks(&self, source: &QString) -> QString {
        QString::from(
            crate::markdown::blocks(&source.to_string())
                .to_string()
                .as_str(),
        )
    }
    pub fn advance_project(self: Pin<&mut Self>, previous: &QString, revision: &QString) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(Command::AdvanceProject(
                previous.to_string(),
                revision.to_string(),
            ));
        }
    }

    pub fn resume_queue(self: Pin<&mut Self>) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::ResumeQueue);
        }
    }

    pub fn cancel_queued(self: Pin<&mut Self>, admission: &QString) {
        let admission = admission.to_string();
        if !admission.is_empty()
            && let Some(commands) = &self.commands
        {
            let _ = commands.send(Command::CancelQueued { admission });
        }
    }

    pub fn choose_approval(self: Pin<&mut Self>, expected: &QString, mode: &QString) -> bool {
        self.backend_state.to_string() == "ready"
            && self.approval_mode == *expected
            && self.commands.as_ref().is_some_and(|tx| {
                tx.send(Command::Approvals {
                    expected: expected.to_string(),
                    mode: mode.to_string(),
                })
                .is_ok()
            })
    }

    pub fn pick_model(self: Pin<&mut Self>, provider: &QString, model: &QString) {
        let (provider, model) = (provider.to_string(), model.to_string());
        if !provider.is_empty()
            && !model.is_empty()
            && provider != "moa"
            && self.guarded_pick.is_none()
            && let Some(commands) = &self.commands
        {
            let _ = commands.send(Command::SetModel(
                json!({"provider":provider,"model":model}),
            ));
        }
    }

    pub fn answer_model_warning(mut self: Pin<&mut Self>, accept: bool) {
        let pick = self.as_mut().rust_mut().guarded_pick.take();
        self.as_mut().set_model_warning(QString::default());
        if accept
            && let Some(payload) = pick
            && let Some(commands) = &self.commands
        {
            let _ = commands.send(Command::SetModel(payload));
        }
    }

    pub fn disconnect_backend(mut self: Pin<&mut Self>) {
        // Invalidate queued replies before another project can reuse this model.
        self.as_mut().rust_mut().generation += 1;
        if let Some(commands) = self.as_mut().rust_mut().commands.take() {
            let _ = commands.send(Command::Disconnect);
        }
        self.as_mut().answer_model_warning(false);
        self.as_mut().set_models(QString::default());
        self.as_mut().set_model(QString::default());
        self.as_mut().replace_rows(Vec::new());
        self.as_mut().show_prompts(None, None);
        self.as_mut().set_approval_mode(QString::default());
        self.as_mut().set_busy(false);
        self.as_mut().set_backend_detail(QString::default());
        self.set_backend_state(QString::from("offline"));
    }
}

#[cfg(not(target_os = "emscripten"))]
struct Link {
    modeling: bool,
    address: String,
    data: PathBuf,
    project: String,
    cwd: PathBuf,
    revision: Option<String>,
    binding: String,
    fresh: bool,
}

#[cfg(not(target_os = "emscripten"))]
impl Link {
    // Capture once, including across transport reconnects. A changed project
    // must not silently become the context for an already composed message.
    fn check_project(&mut self) -> Result<(), AgentError> {
        if self.project.is_empty() {
            return Ok(());
        }
        let context = service(self, "project.context", json!({}))?;
        self.check_snapshot(&context)
    }

    fn advance(&mut self, previous: &str, revision: String) {
        if self.revision.as_deref() == Some(previous) && !revision.is_empty() {
            self.revision = Some(revision);
        }
    }

    fn check_snapshot(&mut self, context: &Value) -> Result<(), AgentError> {
        let folder = context["folder"]
            .as_str()
            .ok_or(AgentError::FolderMismatch)?;
        if self.cwd != std::path::Path::new(folder) || !self.cwd.is_dir() {
            return Err(AgentError::FolderMismatch);
        }
        let revision = context["revision"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or(AgentError::StaleRevision)?;
        if self
            .revision
            .as_deref()
            .is_some_and(|saved| saved != revision)
        {
            return Err(AgentError::StaleRevision);
        }
        self.revision.get_or_insert_with(|| revision.to_owned());
        Ok(())
    }
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn stale_revision_is_refused_without_writing() {
    let folder = std::env::current_dir().unwrap();
    let mut link = Link {
        modeling: false,
        address: String::new(),
        data: PathBuf::new(),
        project: "prj-example".into(),
        cwd: folder.clone(),
        binding: String::new(),
        fresh: true,
        revision: None,
    };
    link.check_snapshot(&json!({"folder":folder,"revision":"rev-original"}))
        .unwrap();
    let stale = link
        .check_snapshot(&json!({"folder":folder,"revision":"rev-next"}))
        .unwrap_err();
    assert_eq!(stale.code(), "stale_revision");
    link.advance("unrelated", "rev-next".into());
    assert_eq!(link.revision.as_deref(), Some("rev-original"));
    let moved = link
        .check_snapshot(&json!({"folder":folder.join("other"),"revision":"rev-original"}))
        .unwrap_err();
    assert_eq!(moved.code(), "folder_mismatch");
    assert_eq!(link.revision.as_deref(), Some("rev-original"));
    assert!(link.binding.is_empty());
    link.advance("rev-original", "rev-next".into());
    link.check_snapshot(&json!({"folder":folder,"revision":"rev-next"}))
        .unwrap();
}
struct Thread {
    handle: cxx_qt::CxxQtThread<qobject::Conversation>,
    generation: u64,
}

fn post(thread: &Thread, f: impl FnOnce(Pin<&mut qobject::Conversation>) + Send + 'static) {
    let generation = thread.generation;
    let _ = thread.handle.queue(move |conv| {
        if conv.generation == generation {
            f(conv);
        }
    });
}

/// The text of a stored message, whether its content is a string or parts.
fn message_text(message: &Value) -> String {
    match &message["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join(""),
        _ => message["text"].as_str().unwrap_or_default().to_owned(),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn history_entries(snapshot: &Value) -> Vec<Value> {
    snapshot["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m["row_id"].as_i64().filter(|id| *id > 0)?;
            let role = m["role"].as_str()?;
            if !matches!(role, "user" | "assistant")
                || m["archived"] == true
                || m["display_metadata"]["model_only"] == true
            {
                return None;
            }
            let text = message_text(m);
            let editable = role == "user"
                && m["content"].is_string()
                && !text.trim().is_empty()
                && m["attachments"].as_array().is_none_or(Vec::is_empty)
                && m["display_metadata"]["withheld_prompt"].is_null();
            Some(json!({"id":id.to_string(),"role":role,"text":text,"editable":editable}))
        })
        .collect()
}

fn attachment_label(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .replace(char::is_control, " ")
}

fn snapshot_row(message: &Value) -> Row {
    let mut row = Row::new(
        message["role"].as_str().unwrap_or_default(),
        message_text(message),
    );
    if row.kind == "user" {
        // A remote gateway's paths are display metadata, never local file inputs.
        row.files = message["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|file| file["path"].as_str())
            .map(attachment_label)
            .filter(|name| !name.is_empty())
            .collect();
        let images = message["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|part| {
                matches!(
                    part["type"].as_str(),
                    Some("image_url" | "input_image" | "image")
                )
            })
            .count();
        for i in row.files.len()..images {
            row.files.push(format!("Image {}", i + 1));
        }
    }
    row
}

#[cfg(not(target_os = "emscripten"))]
fn snapshot_rows(snapshot: &Value) -> Vec<Row> {
    snapshot["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| {
            matches!(m["role"].as_str(), Some("user" | "assistant"))
                && m["archived"] != true
                && m["display_metadata"]["model_only"] != true
        })
        .map(snapshot_row)
        .filter(|r| !r.text.is_empty() || !r.files.is_empty())
        .collect()
}

#[cfg(not(target_os = "emscripten"))]
fn service(link: &Link, op: &str, args: Value) -> Result<Value, AgentError> {
    let reply = studio_service::client::request(
        &link.data,
        op,
        (!link.project.is_empty()).then_some(link.project.as_str()),
        args,
    )
    .map_err(|e| AgentError::Protocol(format!("project service: {e}")))?;
    if reply["ok"] != true {
        return Err(AgentError::Protocol(format!(
            "project service refused {op}: {}",
            reply["error"].as_str().unwrap_or("unknown")
        )));
    }
    Ok(reply)
}

/// Explicit selections never fall back to another session or gateway profile.
#[cfg(not(target_os = "emscripten"))]
fn project_session(
    gateway: &mut Gateway,
    link: &mut Link,
    thread: &Thread,
    profile: &str,
) -> Result<(String, String), AgentError> {
    let mut args = json!({"gateway_profile":profile});
    if !link.binding.is_empty() {
        args["request_id"] = json!(link.binding);
    }
    let mut conversation = Value::Null;
    if !link.fresh || !link.binding.is_empty() {
        conversation = service(link, "conversation.current", args)?["conversation"].take();
    }
    if conversation.is_null() {
        conversation = service(
            link,
            "conversation.reserve",
            json!({"gateway_profile":profile}),
        )?["conversation"]
            .take();
    }
    let request_id = conversation["request_id"]
        .as_str()
        .ok_or_else(|| AgentError::Protocol("Missing Studio session binding".into()))?;
    let bound = request_id.to_owned();
    link.binding.clone_from(&bound);
    post(thread, move |conv| {
        conv.set_binding_id(QString::from(bound.as_str()))
    });
    if let Some(sid) = conversation["session_id"].as_str() {
        return Ok((sid.to_owned(), request_id.to_owned()));
    }
    let cwd = (!link.cwd.as_os_str().is_empty()).then_some(link.cwd.as_path());
    let created = gateway.create_session(request_id, cwd)?;
    let sid = created["session_id"]
        .as_str()
        .ok_or_else(|| AgentError::Protocol("session.create returned no session_id".into()))?
        .to_owned();
    service(
        link,
        "conversation.bind",
        json!({"gateway_profile": profile, "request_id": request_id, "session_id": sid}),
    )?;
    Ok((sid, request_id.to_owned()))
}

fn approval_text(prompt: &Value) -> String {
    let label = ["description", "message", "title"]
        .iter()
        .find_map(|k| prompt[*k].as_str().filter(|s| !s.is_empty()));
    match (label, prompt["command"].as_str().filter(|s| !s.is_empty())) {
        (Some(label), Some(command)) if label != command => format!("{label}\n{command}"),
        (_, Some(command)) => command.to_owned(),
        (label, None) => label.unwrap_or("The agent asks to run a tool.").to_owned(),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn run(
    thread: &Thread,
    commands: &mpsc::Receiver<Command>,
    mut link: Link,
) -> Result<(), AgentError> {
    // A lost connection (owner restart, network blip) reconnects in place:
    // the session binding is durable, so the conversation resumes from the
    // owner's snapshot. Contract failures do not retry.

    let mut attempts = 0u32;
    loop {
        let outcome = run_attached(thread, commands, &mut link, &mut attempts);
        match outcome {
            Ok(()) => return Ok(()),
            Err(err)
                if matches!(
                    err.code(),
                    "transport" | "timeout" | "gateway_refused" | "hermes_unavailable"
                ) =>
            {
                attempts += 1;
                if attempts > 5 {
                    return Err(err);
                }
                let message =
                    format!("Connection lost: {err} · reconnecting (attempt {attempts}/5)…");
                post(thread, move |mut conv| {
                    conv.as_mut()
                        .set_backend_state(QString::from("reconnecting"));
                    conv.as_mut().show_prompts(None, None);
                    conv.notice(message);
                });
                for _ in 0..30 {
                    while let Ok(command) = commands.try_recv() {
                        match command {
                            Command::Disconnect => return Ok(()),
                            Command::AdvanceProject(old, new) => link.advance(&old, new),
                            Command::Send {
                                text,
                                submission_id,
                                attachments,
                            } => {
                                unsent(thread, &submission_id, &text, &attachments);
                            }
                            Command::Correct {
                                text,
                                submission_id,
                                ..
                            } => {
                                unsent(thread, &submission_id, &text, &[]);
                            }
                            _ => post(thread, |conv| {
                                conv.notice("Disconnected. Action not sent.".into())
                            }),
                        }
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
fn unsent(thread: &Thread, id: &str, text: &str, files: &[String]) {
    let err = AgentError::Protocol("Disconnected before sending.".into());
    failed_delivery(thread, &err, id, text, files);
}

#[cfg(not(target_os = "emscripten"))]
fn failed_delivery(thread: &Thread, err: &AgentError, id: &str, text: &str, files: &[String]) {
    let unknown = matches!(err, AgentError::Timeout(_) | AgentError::Transport(_));
    let record = json!({"id":id,"unknown":unknown,"text":text,"files":files,"reason":refusal(err)})
        .to_string();
    post(thread, move |conv| {
        conv.delivery_failed(QString::from(record.as_str()))
    });
}

#[cfg(not(target_os = "emscripten"))]
fn run_attached(
    thread: &Thread,
    commands: &mpsc::Receiver<Command>,
    link: &mut Link,
    attempts: &mut u32,
) -> Result<(), AgentError> {
    link.check_project()?;
    let mut gateway = crate::gateways::connect(&link.data, &link.address)?;
    let profile = if link.address.is_empty() {
        gateway.endpoint.profile_id.clone()
    } else {
        format!("{}/{}", link.address, gateway.endpoint.profile_id)
    };
    let stale = gateway.stale_owner;
    let (sid, request) = project_session(&mut gateway, link, thread, &profile)?;
    let snapshot = gateway.resume(&sid)?;
    let info = gateway.call("session.info", json!({"session_id": sid}))?;
    if !link.project.is_empty()
        && let Some(cwd) = info["cwd"].as_str().filter(|p| !p.is_empty())
        && link.cwd != std::path::Path::new(cwd)
    {
        return Err(AgentError::FolderMismatch);
    }
    if link.modeling && !link.address.is_empty() {
        studio_agent::modeling::Toolkit::installed()
            .map_err(|e| AgentError::Protocol(e.into()))?
            .check_remote(&mut gateway, &sid, &link.cwd)?;
    }
    // Controls, answers and edits name the execution and revision this
    // conversation last saw from the owner, never a fresh read.
    let mut fences = Fences::new(format!("studio-{}", studio_project::RequestId::generate()));
    fences.snapshot(&sid, &snapshot);
    let rows = snapshot_rows(&snapshot);
    let running = snapshot["running"] == true;
    let mut preview = None;
    let pending = prompt_of(&snapshot, "approval");
    let asked = prompt_of(&snapshot, "clarify");
    // The composer bar's model menu reads the owner's cached catalog.
    let models = gateway
        .model_catalog(&sid)
        .map(|reply| {
            let providers: Vec<Value> = reply["providers"]
                .as_array()
                .map(|rows| {
                    rows.iter()
                        .map(|p| {
                            json!({
                                "slug": p["slug"],
                                "name": p["name"],
                                "models": p["models"],
                                "is_current": p["is_current"],
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({"providers": providers}).to_string()
        })
        .unwrap_or_else(|_| json!({"providers": []}).to_string());
    let mode = info["approval_mode"]
        .as_str()
        .unwrap_or("unknown")
        .to_owned();

    let model = info["model"].as_str().unwrap_or_default().to_owned();
    let catalog = skill_names(&info["skills"]);
    let skills = catalog.to_string();
    let title = info["title"].as_str().unwrap_or_default().to_owned();
    // The backend's policy for text typed during a turn; an owner without
    // the getter behaves as `interrupt`.
    let busy_input = gateway
        .call("config.get", json!({"key": "busy", "session_id": sid}))
        .ok()
        .and_then(|reply| reply["value"].as_str().map(busy_mode))
        .unwrap_or("interrupt");
    let queue = queue_of(&snapshot).to_string();
    remember_model(link, "hermes", &profile, &sid, &model);
    remember_title(link, &profile, &request, &title);
    let detail = if stale {
        format!("{profile} · gateway predates the installed Hermes; restart it")
    } else {
        gateway.endpoint.profile_id.clone()
    };
    let folder = info["cwd"].as_str().unwrap_or_default().to_owned();
    // Limit consecutive failures, not the lifetime of a long-running chat.
    *attempts = 0;
    post(thread, move |mut conv| {
        conv.as_mut()
            .set_working_folder(QString::from(folder.as_str()));
        conv.as_mut().replace_rows(rows);
        conv.as_mut().set_history(QString::default());
        conv.as_mut().set_busy(running);
        conv.as_mut()
            .set_approval_mode(QString::from(mode.as_str()));
        conv.as_mut().show_prompts(pending, asked);
        conv.as_mut().set_model(QString::from(model.as_str()));
        conv.as_mut().set_skills(QString::from(skills.as_str()));
        conv.as_mut().set_title(QString::from(title.as_str()));
        conv.as_mut().set_busy_input_mode(QString::from(busy_input));
        conv.as_mut().answer_model_warning(false);
        conv.as_mut().set_models(QString::from(models.as_str()));
        conv.as_mut().set_queue(QString::from(queue.as_str()));
        conv.as_mut()
            .set_backend_detail(QString::from(detail.as_str()));
        conv.set_backend_state(QString::from("ready"));
    });

    // Queued input belongs to the FIFO until its own execution starts.
    // Keep original attachment labels, never infer identity from prompt text.
    let mut waiting = std::collections::HashMap::<String, Row>::new();
    for item in snapshot["pending"].as_array().into_iter().flatten() {
        if let Some(id) = queued_id(item) {
            waiting.insert(
                id,
                Row::new("user", item["text"].as_str().unwrap_or_default()),
            );
        }
    }
    loop {
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Send {
                    text,
                    submission_id,
                    attachments,
                } => {
                    let sent = link
                        .check_project()
                        .and_then(|()| {
                            prepare_input(&mut gateway, &sid, &text, &attachments, &catalog)
                        })
                        .and_then(|input| match input {
                            Input::Prompt { message, images } => gateway
                                .submit(&sid, &submission_id, &message, &images)
                                .inspect(|receipt| fences.adopt_receipt(receipt))
                                .map(|receipt| {
                                    (receipt["voice_stopped"] != true).then_some(receipt)
                                }),
                            Input::Output(output) => {
                                let command = text.clone();
                                post(thread, move |mut conv| {
                                    conv.as_mut().push(Row::new("user", command));
                                    conv.push(Row::new("assistant", output));
                                });
                                Ok(None)
                            }
                        });
                    match sent {
                        Ok(Some(receipt)) => {
                            let mut row = Row::new("user", text);
                            row.files = attachments
                                .iter()
                                .map(|name| attachment_label(name))
                                .collect();
                            if let Some(id) = queued_id(&receipt) {
                                waiting.insert(id, row);
                            } else {
                                post(thread, move |conv| conv.push(row));
                            }
                        }
                        Ok(None) => post(thread, |conv| conv.set_busy(false)),
                        Err(err) => {
                            failed_delivery(thread, &err, &submission_id, &text, &attachments);
                            if matches!(
                                err,
                                AgentError::Timeout(_)
                                    | AgentError::Transport(_)
                                    | AgentError::SignIn
                                    | AgentError::StaleRevision
                                    | AgentError::FolderMismatch
                            ) {
                                return Err(err);
                            }
                            let running = gateway.resume(&sid)?["running"] == true;
                            post(thread, move |conv| conv.set_busy(running));
                        }
                    }
                    refresh_queue(&mut gateway, &sid, thread);
                }
                Command::Correct {
                    text,
                    submission_id,
                    steer,
                } => {
                    if let Err(error) = link.check_project() {
                        failed_delivery(thread, &error, &submission_id, &text, &[]);
                        return Err(error);
                    }
                    let method = if steer {
                        "session.steer"
                    } else {
                        "session.redirect"
                    };
                    let verdict = fences
                        .correction(&sid, &text)
                        .and_then(|params| gateway.call(method, params))
                        .inspect(|ack| fences.adopt_receipt(ack));
                    let status = verdict
                        .as_ref()
                        .ok()
                        .and_then(|ack| ack["status"].as_str())
                        .unwrap_or_default();
                    if let Some(id) = verdict.as_ref().ok().and_then(queued_id) {
                        waiting.insert(id, Row::new("user", text));
                        refresh_queue(&mut gateway, &sid, thread);
                    } else if matches!(status, "redirected" | "queued") {
                        // The reply so far ends where the correction lands;
                        // the turn's output after it is a new reply.
                        post(thread, move |mut conv| {
                            if conv
                                .rows
                                .last()
                                .is_some_and(|r| r.kind == "assistant" && r.streaming)
                            {
                                conv.as_mut().update_last(|row| row.streaming = false);
                            }
                            conv.push(Row::new("user", text))
                        });
                    } else if verdict
                        .as_ref()
                        .is_ok_and(|ack| ack["voice_stopped"] == true)
                    {
                        // A stop phrase ended a voice chat; no turn took it.
                    } else if undelivered_correction(&verdict) {
                        // The turn this pane saw running is gone: the words
                        // are the next prompt instead.
                        let sent = gateway
                            .submit(&sid, &submission_id, &text, &[])
                            .inspect(|receipt| fences.adopt_receipt(receipt));
                        if let Some(id) = sent.as_ref().ok().and_then(queued_id) {
                            waiting.insert(id, Row::new("user", text));
                            refresh_queue(&mut gateway, &sid, thread);
                            continue;
                        }
                        if let Err(err) = &sent {
                            failed_delivery(thread, err, &submission_id, &text, &[]);
                        }
                        post(thread, move |mut conv| match sent {
                            Ok(_) => {
                                conv.as_mut().set_busy(true);
                                conv.push(Row::new("user", text));
                            }
                            Err(err) => conv.notice(format!("Not sent: {}", refusal(&err))),
                        });
                    } else {
                        if let Err(err) = &verdict {
                            failed_delivery(thread, err, &submission_id, &text, &[]);
                        }
                        let message = match verdict {
                            Err(AgentError::Transport(_) | AgentError::Timeout(_)) => {
                                "Correction delivery unknown.".into()
                            }
                            Err(err) => format!("Not sent: {}", refusal(&err)),
                            Ok(_) => "Hermes did not take the correction.".to_owned(),
                        };
                        post(thread, move |conv| conv.notice(message));
                    }
                }
                Command::Respond {
                    displayed,
                    response,
                } => {
                    match gateway.respond(&fences, &sid, &displayed, &response) {
                        Ok(()) if displayed["kind"] == "clarify" => {
                            post(thread, move |conv| conv.confirmed_answer(response))
                        }
                        Ok(()) => post(thread, move |conv| {
                            conv.notice(if response == "deny" {
                                "You denied the action.".into()
                            } else {
                                "You allowed the action once.".into()
                            })
                        }),
                        Err(err) => {
                            let message = format!("Response not confirmed: {}", refusal(&err));
                            post(thread, move |conv| conv.notice(message));
                            if matches!(err, AgentError::Timeout(_) | AgentError::Transport(_)) {
                                return Err(err);
                            }
                        }
                    }
                    refresh_prompts(&mut gateway, &sid, &mut fences, thread)?;
                }
                Command::Stop => {
                    let stopped = fences
                        .interrupt(&sid)
                        .and_then(|params| gateway.call("session.interrupt", params));
                    match &stopped {
                        Ok(_) => {
                            post(thread, |conv| conv.finish_stop(true, String::new()));
                            // The FIFO may now be parked: read it back.
                            refresh_queue(&mut gateway, &sid, thread);
                        }
                        Err(err) => {
                            let message = format!("Not stopped: {}", refusal(err));
                            post(thread, move |conv| conv.finish_stop(false, message));
                        }
                    }
                }
                Command::Rename { title } => {
                    let renamed =
                        gateway.mutate(&mut fences, &sid, "rename", json!({"title":title}));
                    match renamed {
                        Ok(_) => {
                            remember_title(link, &profile, &request, &title);
                            post(thread, move |conv| {
                                conv.set_title(QString::from(title.as_str()))
                            });
                        }
                        Err(err) => {
                            let message = match &err {
                                AgentError::Rpc { code: -32601, .. } => {
                                    "This Hermes backend cannot rename sessions.".to_owned()
                                }
                                _ => format!("Not renamed: {}", refusal(&err)),
                            };
                            post(thread, move |conv| conv.notice(message));
                        }
                    }
                }
                Command::AdvanceProject(old, new) => link.advance(&old, new),
                Command::ResumeQueue => {
                    let released = gateway.call("prompt.resume_queue", json!({"session_id": sid}));
                    if let Err(err) = released {
                        let message = format!("Not released: {}", refusal(&err));
                        post(thread, move |conv| conv.notice(message));
                    }
                    refresh_queue(&mut gateway, &sid, thread);
                }
                Command::CancelQueued { admission } => {
                    // prompt.cancel on a started admission interrupts it. Never
                    // trust a button from an older snapshot after FIFO promotion.
                    let latest = queue_of(&gateway.resume(&sid)?);
                    if !latest["rows"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row["id"] == admission))
                    {
                        post(thread, move |conv| {
                            conv.set_queue(QString::from(latest.to_string().as_str()))
                        });
                        continue;
                    }
                    let cancelled = gateway.call(
                        "prompt.cancel",
                        json!({"session_id": sid, "admission_id": admission}),
                    );
                    if let Err(err) = cancelled {
                        let message = format!("Not removed: {}", refusal(&err));
                        post(thread, move |conv| conv.notice(message));
                    } else {
                        waiting.remove(&admission);
                    }
                    refresh_queue(&mut gateway, &sid, thread);
                }
                Command::Approvals { expected, mode } => {
                    let result = gateway.change_approvals(&sid, &expected, &mode);
                    let actual = match &result {
                        Ok(()) => mode,
                        Err(_) => gateway.call("session.info", json!({"session_id":sid}))?["approval_mode"]
                            .as_str().unwrap_or("unknown").to_owned(),
                    };
                    let problem = result.as_ref().err().map(refusal).unwrap_or_default();
                    post(thread, move |mut conv| {
                        conv.as_mut()
                            .set_approval_mode(QString::from(actual.as_str()));
                        conv.approval_saved(QString::from(problem.as_str()));
                    });
                }
                Command::SetModel(mut payload) => {
                    match gateway.mutate(&mut fences, &sid, "model", payload.clone()) {
                        Ok(reply) if reply["status"] == "confirmation_required" => {
                            if let Some(token) = reply["confirm"].as_str().filter(|s| !s.is_empty())
                            {
                                let message = format!(
                                    "{} · {}\n{}",
                                    payload["model"].as_str().unwrap_or_default(),
                                    payload["provider"].as_str().unwrap_or_default(),
                                    reply["confirm_message"]
                                        .as_str()
                                        .unwrap_or("Confirm this model change?")
                                );
                                payload["confirm"] = json!(token);
                                post(thread, move |mut conv| {
                                    conv.as_mut().rust_mut().guarded_pick = Some(payload);
                                    conv.set_model_warning(QString::from(message.as_str()));
                                });
                            } else {
                                post(thread, |conv| {
                                    conv.notice(
                                        "Not switched: missing gateway confirmation.".into(),
                                    )
                                });
                            }
                        }
                        Ok(reply) if reply["revision"].is_i64() || reply["status"] == "noop" => {
                            let info = gateway.call("session.info", json!({"session_id":sid}))?;
                            if let Some(model) = info["model"].as_str().map(str::to_owned) {
                                remember_model(link, "hermes", &profile, &sid, &model);
                                post(thread, move |conv| {
                                    conv.set_model(QString::from(model.as_str()))
                                });
                            }
                        }
                        Ok(_) => post(thread, |conv| {
                            conv.notice("Model switch not acknowledged by Hermes.".into())
                        }),
                        Err(err) => {
                            let message = format!("Not switched: {}", refusal(&err));
                            post(thread, move |conv| conv.notice(message));
                        }
                    }
                }
                Command::History(action, target, text) => {
                    let result = (|| -> Result<(), AgentError> {
                        if action == "inspect" {
                            let snap = gateway.resume(&sid)?;
                            if snap["running"] == true {
                                return Err(AgentError::Protocol("Turn still running".into()));
                            }
                            let entries = history_entries(&snap);
                            let display = json!(entries).to_string();
                            let mut guard = Fences::new(format!(
                                "studio-{}",
                                studio_project::RequestId::generate()
                            ));
                            guard.snapshot(&sid, &snap);
                            preview = Some((guard, entries));
                            post(thread, move |mut conv| {
                                conv.as_mut().set_busy(false);
                                conv.set_history(QString::from(display.as_str()));
                            });
                            return Ok(());
                        }
                        link.check_project()?;
                        let invalid = || {
                            AgentError::Protocol("Reopen history and select a live message.".into())
                        };
                        let (mut guard, entries) = preview.take().ok_or_else(invalid)?;
                        let entry = entries
                            .iter()
                            .find(|e| e["id"] == target)
                            .ok_or_else(invalid)?;
                        let id = target.parse::<i64>().map_err(|_| invalid())?;
                        if action == "branch" {
                            let receipt = gateway.mutate(
                                &mut guard,
                                &sid,
                                "branch",
                                json!({"through_message_id":id}),
                            )?;
                            let child = receipt["branched_session_id"]
                                .as_str()
                                .filter(|s| !s.is_empty() && *s != sid)
                                .ok_or_else(invalid)?;
                            let reserved = service(
                                link,
                                "conversation.reserve",
                                json!({"gateway_profile":profile}),
                            )?;
                            let binding = reserved["conversation"]["request_id"]
                                .as_str()
                                .ok_or_else(invalid)?
                                .to_owned();
                            service(
                                link,
                                "conversation.bind",
                                json!({"gateway_profile":profile,"request_id":binding,"session_id":child}),
                            )?;
                            remember_title(link, &profile, &binding, "Branched conversation");
                            post(thread, move |mut conv| {
                                conv.as_mut().set_busy(false);
                                conv.branched(QString::from(binding.as_str()));
                            });
                            return Ok(());
                        }
                        if entry["role"] != "user" {
                            return Err(invalid());
                        }
                        let next = match action.as_str() {
                            "rewind" => None,
                            "edit" if entry["editable"] == true && !text.trim().is_empty() => {
                                Some(text)
                            }
                            "retry" if entry["editable"] == true => {
                                Some(entry["text"].as_str().ok_or_else(invalid)?.to_owned())
                            }
                            _ => return Err(invalid()),
                        };
                        let receipt = gateway.mutate(
                            &mut guard,
                            &sid,
                            "rewind",
                            json!({"target_message_id":id}),
                        )?;
                        let snap = gateway.resume(&sid)?;
                        fences.snapshot(&sid, &snap);
                        let rows = snapshot_rows(&snap);
                        post(thread, move |conv| conv.replace_rows(rows));
                        if !receipt["revision"].is_i64()
                            || snap["revision"] != receipt["revision"]
                            || snap["running"] == true
                            || history_entries(&snap).iter().any(|e| e["id"] == target)
                        {
                            return Err(invalid());
                        }
                        if let Some(prompt) = next {
                            let submission =
                                format!("studio-{}", studio_project::RequestId::generate());
                            let ack =
                                gateway
                                    .submit(&sid, &submission, &prompt, &[])
                                    .map_err(|err| {
                                        failed_delivery(thread, &err, &submission, &prompt, &[]);
                                        AgentError::Protocol(format!(
                                            "History rewound. Replacement not confirmed: {err}"
                                        ))
                                    })?;
                            fences.adopt_receipt(&ack);
                            post(thread, move |conv| conv.push(Row::new("user", prompt)));
                        } else {
                            post(thread, |conv| conv.set_busy(false));
                        }
                        Ok(())
                    })();
                    if let Err(err) = result {
                        let message = format!("History: {}", refusal(&err));
                        post(thread, move |mut conv| {
                            conv.as_mut().set_busy(false);
                            conv.notice(message);
                        });
                    }
                }
                Command::Disconnect => {
                    gateway.close();
                    return Ok(());
                }
            }
        }
        let Some(event) = gateway.next_event(Duration::from_millis(150))? else {
            continue;
        };
        if event.session_id != sid && !event.session_id.is_empty() {
            continue;
        }
        if fences.admit(&event) == Admission::Drop {
            continue;
        }
        if let Some(id) = &event.admission_id
            && let Some(row) = waiting.remove(id)
        {
            post(thread, move |mut conv| {
                conv.as_mut().set_busy(true);
                conv.push(row);
            });
            refresh_queue(&mut gateway, &sid, thread);
        }
        match event.kind.as_str() {
            "approval.request" | "clarify.request" | "approval.settled" | "clarify.settled" => {
                refresh_prompts(&mut gateway, &sid, &mut fences, thread)?;
            }
            other => {
                let queue_changed = matches!(other, "message.start" | "message.complete");
                apply(thread, event);
                // The FIFO may run on behind a settled turn.
                if queue_changed {
                    refresh_queue(&mut gateway, &sid, thread);
                }
            }
        }
    }
}

/// Post the queue as the owner currently reports it.
#[cfg(not(target_os = "emscripten"))]
fn refresh_queue(gateway: &mut Gateway, sid: &str, thread: &Thread) {
    let Ok(snapshot) = gateway.resume(sid) else {
        return;
    };
    let queue = queue_of(&snapshot).to_string();
    post(thread, move |conv| {
        conv.set_queue(QString::from(queue.as_str()))
    });
}

/// The open prompt of one kind (`approval` or `clarify`) in a snapshot.
#[cfg(not(target_os = "emscripten"))]
fn prompt_of(snapshot: &Value, kind: &str) -> Option<Value> {
    snapshot["prompts"]
        .as_array()
        .and_then(|p| p.iter().find(|p| p["kind"] == kind))
        .cloned()
}

#[cfg(not(target_os = "emscripten"))]
fn refresh_prompts(
    gateway: &mut Gateway,
    sid: &str,
    fences: &mut Fences,
    thread: &Thread,
) -> Result<(), AgentError> {
    let snapshot = gateway.resume(sid)?;
    fences.snapshot(sid, &snapshot);
    let approval = prompt_of(&snapshot, "approval");
    let clarify = prompt_of(&snapshot, "clarify");
    let running = snapshot["running"] == true;
    post(thread, move |mut conv| {
        conv.as_mut().set_busy(running);
        conv.show_prompts(approval, clarify);
    });
    Ok(())
}

/// The owner's typed refusals in the user's words; anything else as is.
#[cfg(not(target_os = "emscripten"))]
fn refusal(err: &AgentError) -> String {
    match err {
        AgentError::Rpc { data, .. } => match data["reason"].as_str() {
            Some("stale_generation") => "that turn already ended".to_owned(),
            Some("revision_conflict") => "the session changed meanwhile; try again".to_owned(),
            _ => err.to_string(),
        },
        AgentError::Protocol(message) => message.clone(),
        _ => err.to_string(),
    }
}

fn question_json(prompt: &Value) -> String {
    json!({
        "question": prompt["question"],
        "choices": prompt["choices"],
        "multi": prompt["multi_select"] == true,
    })
    .to_string()
}

/// Every advertised skill name, from the catalog grouped by category.
#[cfg(not(target_os = "emscripten"))]
fn skill_names(catalog: &Value) -> Value {
    let mut names: Vec<&str> = catalog
        .as_object()
        .into_iter()
        .flat_map(|groups| groups.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    names.sort_unstable();
    names.dedup();
    json!(names)
}

#[cfg(not(target_os = "emscripten"))]
enum Input {
    Prompt {
        message: String,
        images: Vec<(String, String)>,
    },
    Output(String),
}

/// Resolve the command before staging anything. Only an advertised skill can
/// take images: a slash command may execute immediately without a prompt.
#[cfg(not(target_os = "emscripten"))]
fn prepare_input(
    gateway: &mut Gateway,
    sid: &str,
    text: &str,
    files: &[String],
    catalog: &Value,
) -> Result<Input, AgentError> {
    let message = if let Some(command) = text.strip_prefix('/') {
        let name = command.split_whitespace().next().unwrap_or_default();
        if !files.is_empty()
            && !catalog
                .as_array()
                .is_some_and(|skills| skills.iter().any(|skill| skill == name))
        {
            return Err(AgentError::Protocol(
                "Attach images to a message or an available skill, not a command.".into(),
            ));
        }
        let reply = resolve_command(gateway, sid, text)?;
        match reply["type"].as_str() {
            Some("skill" | "send") => reply["message"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| AgentError::Protocol("Hermes returned an empty prompt".into()))?
                .to_owned(),
            Some("exec") if files.is_empty() => {
                return Ok(Input::Output(
                    reply["output"].as_str().unwrap_or_default().to_owned(),
                ));
            }
            _ => {
                return Err(AgentError::Protocol(format!(
                    "Hermes does not run /{name} from Studio"
                )));
            }
        }
    } else {
        text.to_owned()
    };
    let images = stage_images(gateway, sid, files)
        .map_err(|err| AgentError::Protocol(format!("Image upload failed: {err}")))?;
    Ok(Input::Prompt { message, images })
}

#[cfg(not(target_os = "emscripten"))]
fn resolve_command(gateway: &mut Gateway, sid: &str, text: &str) -> Result<Value, AgentError> {
    let mut words = text.split_whitespace();
    if words.next() == Some("/reload") && words.next() == Some("mcp") {
        let mut params = json!({"session_id":sid});
        if let Some(answer) = words.next() {
            if words.next().is_some() {
                return Err(AgentError::Protocol(
                    "Use /reload mcp followed by one answer.".into(),
                ));
            }
            params["answer"] = json!(answer);
        }
        let reply = gateway.call("reload.mcp", params)?;
        return Ok(json!({"type":"exec", "output": reload_result(&reply)?}));
    }
    let reply = match gateway.call("slash.exec", json!({"session_id": sid, "command": text})) {
        Ok(reply) => reply,
        Err(AgentError::Rpc { code: -32601, .. }) => {
            return Err(AgentError::Protocol(
                "This Hermes gateway does not support slash commands.".into(),
            ));
        }
        Err(AgentError::Rpc { message, data, .. })
            if message.contains("unsupported_command")
                || data["reason"] == "unsupported_command" =>
        {
            return Err(AgentError::Protocol(format!(
                "Hermes has no command {} it runs from Studio",
                text.split_whitespace().next().unwrap_or(text)
            )));
        }
        Err(err) => return Err(err),
    };
    Ok(reply)
}

#[cfg(not(target_os = "emscripten"))]
fn reload_result(reply: &Value) -> Result<String, AgentError> {
    let message = reply["message"].as_str().unwrap_or_default();
    match reply["status"].as_str() {
        Some("confirm_required" | "cancelled") if !message.is_empty() => Ok(message.to_owned()),
        Some("reloaded") => {
            let status = match reply["session"].as_str() {
                Some("busy") => {
                    "This chat is busy. Run /reload mcp again when the turn ends.".to_owned()
                }
                Some("applied" | "unchanged") => {
                    let servers =
                        serde_json::from_value::<Vec<String>>(reply["session_servers"].clone())
                            .map_err(|_| {
                                AgentError::Protocol(
                                    "Hermes did not report this chat’s tool servers.".into(),
                                )
                            })?;
                    if servers.is_empty() {
                        "No MCP servers are available in this chat.".to_owned()
                    } else {
                        format!("MCP servers in this chat: {}", servers.join(", "))
                    }
                }
                _ => "Hermes did not confirm this chat’s tool settings.".to_owned(),
            };
            Ok(format!("{status}\n{message}"))
        }
        _ => Err(AgentError::Protocol(
            "Hermes did not confirm the tool reload.".into(),
        )),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn remember_model(link: &Link, harness: &str, profile: &str, sid: &str, model: &str) {
    if !model.is_empty() {
        let _ = service(
            link,
            "conversation.model",
            json!({"harness":harness,"gateway_profile":profile,"request_id":link.binding,"session_id":sid,"model":model}),
        );
    }
}

/// Keeps the session's title beside Studio's record, for the Sessions list.
#[cfg(not(target_os = "emscripten"))]
fn remember_title(link: &Link, profile: &str, request: &str, title: &str) {
    if title.is_empty() {
        return;
    }
    let _ = service(
        link,
        "conversation.title",
        json!({"gateway_profile": profile, "request_id": request, "title": title}),
    );
}

/// A tool call's one-line description while it runs.
fn tool_row_text(name: &str, args_text: Option<&str>) -> String {
    match args_text.map(str::trim) {
        Some(args) if !args.is_empty() => format!("{name} · {args}"),
        _ => name.to_owned(),
    }
}

/// A finished tool call's line: the summary where the owner gave one, else
/// the name and how long it took.
#[cfg(not(target_os = "emscripten"))]
fn tool_done_text(name: &str, summary: Option<&str>, duration_s: Option<f64>) -> String {
    if let Some(summary) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        return summary.to_owned();
    }
    match duration_s {
        Some(seconds) => format!("{name} · {:.1}s", seconds),
        None => name.to_owned(),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn queued_id(receipt: &Value) -> Option<String> {
    if receipt["status"] != "queued" {
        return None;
    }
    receipt["admission_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}
/// Delivery reconciliation includes a claimed input. Only waiting inputs
/// may appear in the removable FIFO; the first idle admission is starting.
#[cfg(not(target_os = "emscripten"))]
fn queue_of(snapshot: &Value) -> Value {
    let held = snapshot["queue_held"] == true;
    let pending = snapshot["pending"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut occupied =
        held || snapshot["running"] == true || pending.iter().any(|r| r["status"] == "started");
    let mut rows = Vec::new();
    let mut delivered = Vec::new();
    for row in pending {
        let Some(id) = row["admission_id"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if !matches!(row["status"].as_str(), Some("queued" | "started")) {
            continue;
        }
        if let Some(input) = row["input_id"].as_str().filter(|s| !s.is_empty()) {
            delivered.push(input);
        }
        if row["status"] == "queued" && occupied {
            rows.push(json!({"id":id,"text":row["text"]}));
        }
        occupied = true;
    }
    json!({"held":held,"rows":rows,"delivered":delivered})
}

#[cfg(not(target_os = "emscripten"))]
fn apply(thread: &Thread, event: SessionEvent) {
    let payload = event.payload;
    match event.kind.as_str() {
        "reasoning.delta" => {
            let Some(text) = payload["text"].as_str().map(str::to_owned) else {
                return;
            };
            post(thread, move |conv| {
                if conv
                    .rows
                    .last()
                    .is_some_and(|r| r.kind == "reasoning" && r.streaming)
                {
                    conv.update_last(|row| row.text.push_str(&text));
                } else {
                    let mut row = Row::streaming("reasoning");
                    row.text = text;
                    conv.push(row);
                }
            });
        }
        "reasoning.available" => {
            let text = payload["text"].as_str().unwrap_or_default().to_owned();
            post(thread, move |mut conv| {
                let open = conv
                    .rows
                    .iter()
                    .any(|r| r.kind == "reasoning" && r.streaming);
                if open {
                    // The block may no longer be the newest row: the reply
                    // can begin while the owner finalises the reasoning.
                    conv.as_mut().update_where(
                        |row| row.kind == "reasoning" && row.streaming,
                        |row| {
                            if !text.is_empty() {
                                row.text = text.clone();
                            }
                            row.streaming = false;
                        },
                    );
                } else if !text.is_empty() {
                    conv.push(Row::new("reasoning", text));
                }
            });
        }
        "tool.start" => {
            let id = payload["tool_id"].as_str().unwrap_or_default().to_owned();
            let name = payload["name"].as_str().unwrap_or_default().to_owned();
            let text = tool_row_text(&name, payload["args_text"].as_str());
            post(thread, move |mut conv| {
                // A restart of the same call id replaces its stale row.
                conv.as_mut().update_where(
                    |row| row.kind == "tool" && row.id == id,
                    |row| row.status = "done".to_owned(),
                );
                let mut row = Row::new("tool", text);
                row.id = id;
                row.status = "running".to_owned();
                conv.push(row);
            });
        }
        "tool.progress" => {
            let id = payload["tool_id"].as_str().unwrap_or_default().to_owned();
            let percent = payload["percent"].as_i64();
            post(thread, move |mut conv| {
                conv.as_mut().update_where(
                    |row| row.kind == "tool" && row.id == id && row.status == "running",
                    move |row| {
                        if let Some(percent) = percent {
                            row.text = format!(
                                "{} · {}%",
                                row.text.split(" · ").next().unwrap_or_default(),
                                percent
                            );
                        }
                    },
                );
            });
        }
        "tool.complete" => {
            let id = payload["tool_id"].as_str().unwrap_or_default().to_owned();
            let name = payload["name"].as_str().unwrap_or_default().to_owned();
            let summary = payload["summary"].as_str();
            let duration = payload["duration_s"].as_f64();
            let text = tool_done_text(&name, summary, duration);
            let failed = payload["is_error"] == true;
            post(thread, move |mut conv| {
                conv.as_mut().update_where(
                    |row| row.kind == "tool" && row.id == id,
                    move |row| {
                        row.text = text.clone();
                        row.status = if failed { "failed" } else { "done" }.to_owned();
                        row.streaming = false;
                    },
                );
            });
        }
        "message.start" => post(thread, |mut conv| {
            conv.as_mut().set_busy(true);
            conv.as_mut().rust_mut().turns += 1;
            conv.push(Row::streaming("assistant"))
        }),
        "message.delta" => {
            let Some(text) = payload["text"].as_str().map(str::to_owned) else {
                return;
            };
            post(thread, move |conv| {
                if conv
                    .rows
                    .last()
                    .is_some_and(|r| r.kind == "assistant" && r.streaming)
                {
                    conv.update_last(|row| row.text.push_str(&text));
                } else {
                    conv.push({
                        let mut row = Row::streaming("assistant");
                        row.text = text;
                        row
                    });
                }
            });
        }
        "message.complete" => {
            if payload["usage"].is_object() {
                let usage = payload["usage"].to_string();
                post(thread, move |conv| {
                    conv.set_usage(QString::from(usage.as_str()))
                });
            }
            let text = payload["text"].as_str().unwrap_or_default().to_owned();
            let status = payload["status"].as_str().unwrap_or("complete").to_owned();
            let warning = payload["warning"].as_str().map(str::to_owned);
            post(thread, move |mut conv| {
                if conv
                    .rows
                    .last()
                    .is_some_and(|r| r.kind == "assistant" && r.streaming)
                {
                    conv.as_mut().update_last(|row| {
                        if !text.is_empty() {
                            row.text = text;
                        }
                        row.streaming = false;
                    });
                } else if !text.is_empty() {
                    conv.as_mut().push(Row::new("assistant", text));
                }
                if status != "complete" {
                    conv.as_mut().notice(format!("The turn ended: {status}."));
                }
                if let Some(warning) = warning {
                    conv.as_mut().notice(warning);
                }
                // The turn settled: no Stop attempt may touch it any more.
                conv.as_mut().rust_mut().stop_attempt = None;
                conv.set_busy(false);
            });
        }
        "session.info" => {
            if let Some(path) = payload["cwd"].as_str().map(str::to_owned) {
                post(thread, move |conv| {
                    conv.set_working_folder(QString::from(path.as_str()))
                });
            }
            if let Some(mode) = payload["approval_mode"].as_str().map(str::to_owned) {
                post(thread, move |conv| {
                    conv.set_approval_mode(QString::from(mode.as_str()))
                });
            }
            if let Some(title) = payload["title"].as_str().map(str::to_owned) {
                post(thread, move |conv| {
                    conv.set_title(QString::from(title.as_str()))
                });
            }
            if let Some(model) = payload["model"].as_str().map(str::to_owned) {
                post(thread, move |conv| {
                    conv.set_model(QString::from(model.as_str()))
                });
            }
        }
        _ => {}
    }
}

#[cfg(not(target_os = "emscripten"))]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "make acceptance-gateway: disposable Hermes skill and image"]
    fn live_skill_with_image() {
        use std::process::{Child, Command, Stdio};
        use std::time::{Duration, Instant};
        struct Owner(Child);
        impl Drop for Owner {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let skill = std::env::var("STUDIO_TEST_SKILL").unwrap();
        let hermes = std::env::var_os("HERMES_CLI").unwrap();
        let addr = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let mut owner = Owner(
            Command::new(&hermes)
                .args([
                    "gateway",
                    "run",
                    "--no-supervise",
                    "--listen",
                    &addr.to_string(),
                ])
                .stdout(Stdio::null())
                .stdin(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut gateway = loop {
            assert!(
                owner.0.try_wait().unwrap().is_none(),
                "disposable Hermes exited"
            );
            if let Ok(ticket) = studio_agent::attach::attach_running(Command::new(&hermes)) {
                assert_eq!(
                    ticket.endpoint.profile_id,
                    std::env::var("HERMES_HOME").unwrap()
                );
                assert_eq!(ticket.url, format!("ws://{addr}/api/ws"));
                break Gateway::open_direct(ticket).unwrap();
            }
            assert!(Instant::now() < deadline, "disposable Hermes did not start");
            std::thread::sleep(Duration::from_millis(200));
        };
        let id = format!("studio-skill-{}", studio_project::RequestId::generate());
        let created = gateway
            .create_session(&id, Some(&std::env::temp_dir()))
            .unwrap();
        let sid = created["session_id"].as_str().unwrap();
        gateway.resume(sid).unwrap();
        let info = gateway
            .call("session.info", json!({"session_id":sid}))
            .unwrap();
        let catalog = skill_names(&info["skills"]);
        let files = [concat!(env!("CARGO_MANIFEST_DIR"), "/assets/brand/icon-16.png").to_owned()];
        let command = format!("/{skill} describe studio-icon");
        let Input::Prompt { message, images } =
            prepare_input(&mut gateway, sid, &command, &files, &catalog).unwrap()
        else {
            panic!("expected a skill prompt")
        };
        assert!(message.contains("studio-icon") && message != command);
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].1, "image/png");
        assert_ne!(images[0].0, files[0]);
        let staged = PathBuf::from(&images[0].0).canonicalize().unwrap();
        assert!(staged.starts_with(&gateway.endpoint.profile_id));
        assert_eq!(
            std::fs::read(staged).unwrap(),
            std::fs::read(&files[0]).unwrap()
        );
        assert!(prepare_input(&mut gateway, sid, "/status", &files, &catalog).is_err());
        assert!(matches!(
            prepare_input(
                &mut gateway,
                sid,
                "/studio-nonexistent-command",
                &[],
                &catalog
            ),
            Err(AgentError::Protocol(_))
        ));
        assert_eq!(gateway.resume(sid).unwrap()["messages"], json!([]));
        gateway.close();
    }

    #[test]
    fn history_only_targets_live_rows_and_keeps_large_ids_exact() {
        let entries = history_entries(&json!({"messages":[
            {"role":"user","row_id":1,"archived":true,"content":"same"},
            {"role":"user","row_id":9007199254740993_i64,"content":"same"},
            {"role":"user","content":"same"},
            {"role":"user","row_id":3,"content":"same","attachments":[{}]},
            {"role":"assistant","row_id":4,"display_metadata":{"model_only":true}}
        ]}));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["id"], "9007199254740993");
        assert_eq!(entries[0]["editable"], true);
        assert_eq!(entries[1]["editable"], false);
    }

    #[test]
    fn resumed_images_keep_their_turn_without_exposing_payloads() {
        let rows = snapshot_rows(&json!({"messages":[
            {"role":"user","content":"","attachments":[{"path":"/remote/plan.png","mime":"image/png"}]},
            {"role":"user","content":[{"type":"text","text":"Check this"},{"type":"image_url","image_url":{"url":"data:image/png;base64,AAAA"}}]},
            {"role":"user","content":"hidden","archived":true},
            {"role":"user","content":"hidden","display_metadata":{"model_only":true},"attachments":[{"path":"/hidden.jpg"}]}
        ]}));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].files, ["plan.png"]);
        assert!(rows[0].text.is_empty());
        assert_eq!(rows[1].text, "Check this");
        assert_eq!(rows[1].files, ["Image 1"]);
    }

    #[test]
    fn snapshot_keeps_user_and_assistant_text_only() {
        let rows = snapshot_rows(&json!({"messages": [
            {"role": "system", "content": "hidden"},
            {"role": "user", "content": "hello"},
            {"role": "tool", "content": "x"},
            {"role": "assistant", "content": [{"type": "text", "text": "hi"}, {"type": "text", "text": "!"}]},
            {"role": "assistant", "content": ""}
        ]}));
        let shown: Vec<_> = rows
            .iter()
            .map(|r| (r.kind.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(shown, [("user", "hello"), ("assistant", "hi!")]);
    }

    #[test]
    fn approval_text_keeps_the_command_visible_under_the_description() {
        assert_eq!(
            approval_text(&json!({"description": "Delete a folder", "command": "rm"})),
            "Delete a folder\nrm"
        );
        assert_eq!(approval_text(&json!({})), "The agent asks to run a tool.");
    }

    #[test]
    fn a_refused_stop_rolls_back_only_while_it_still_owns_the_pane() {
        // Still the same turn, nothing else running: undo the stopped state.
        assert!(stop_owns(false, 3, 3));
        // The turn settled (count moved) or a newer send made it busy: keep.
        assert!(!stop_owns(false, 4, 3));
        assert!(!stop_owns(true, 3, 3));
    }

    #[test]
    fn only_waiting_admissions_are_removable() {
        let mut snap = json!({"pending":[{"admission_id":"a","status":"queued","input_id":"first","text":"same"}]});
        assert_eq!(queue_of(&snap)["rows"], json!([]));
        snap["pending"][0]["status"] = json!("started");
        snap["running"] = json!(true);
        assert_eq!(queue_of(&snap)["rows"], json!([]));
        snap["pending"]
            .as_array_mut()
            .unwrap()
            .push(json!({"admission_id":"b","status":"queued","input_id":"second","text":"same"}));
        assert_eq!(
            queue_of(&snap),
            json!({"held":false,"rows":[{"id":"b","text":"same"}],"delivered":["first","second"]})
        );
        snap["pending"].as_array_mut().unwrap().remove(0);
        snap["running"] = json!(false);
        snap["queue_held"] = json!(true);
        assert_eq!(queue_of(&snap)["rows"].as_array().unwrap().len(), 1);
        snap["pending"][0]["status"] = json!("started");
        assert_eq!(queue_of(&snap)["rows"], json!([]));
        assert_eq!(
            queue_of(&json!({})),
            json!({"held":false,"rows":[],"delivered":[]})
        );
    }

    #[test]
    fn tool_rows_name_the_call_then_its_outcome() {
        assert_eq!(
            tool_row_text("read_file", Some(" load.lp ")),
            "read_file · load.lp"
        );
        assert_eq!(tool_row_text("solve", None), "solve");
        assert_eq!(tool_row_text("solve", Some("  ")), "solve");
        assert_eq!(
            tool_done_text("solve", Some("Best plan 98/100"), Some(1.24)),
            "Best plan 98/100"
        );
        assert_eq!(
            tool_done_text("solve", Some("  "), Some(1.24)),
            "solve · 1.2s"
        );
        assert_eq!(tool_done_text("solve", None, None), "solve");
    }

    #[test]
    fn sending_follows_the_desktop_composer_rules() {
        // Idle: a plain send; an open question takes the text as its answer.
        assert_eq!(send_action(false, false, false, "interrupt", "hi"), "send");
        assert_eq!(send_action(true, true, true, "steer", "Van 2"), "answer");
        // During a turn: empty stops, text follows the backend policy.
        assert_eq!(send_action(true, false, false, "steer", "  "), "stop");
        assert_eq!(
            send_action(true, false, false, "interrupt", "no"),
            "redirect"
        );
        assert_eq!(send_action(true, false, false, "Steer", "no"), "steer");
        assert_eq!(send_action(true, false, false, "queue", "no"), "queue");
        assert_eq!(send_action(true, false, false, "", "no"), "redirect");
        // Slash commands and input while the turn waits on the user queue.
        assert_eq!(send_action(true, false, false, "steer", "/help"), "queue");
        assert_eq!(send_action(true, true, false, "steer", "later"), "queue");
    }
}
