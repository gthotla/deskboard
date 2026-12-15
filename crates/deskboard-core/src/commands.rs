use crate::model::NoteColor;

#[derive(Debug, Clone)]
pub enum BoardCommand {
    AddNote,
    AddTask,
    ToggleTask(String),
    MoveNote {
        id: String,
        x: f32,
        y: f32,
    },
    ResizeNote {
        id: String,
        w: f32,
        h: f32,
    },
    ChangeNoteColor {
        id: String,
        color: NoteColor,
    },
    TogglePinned(String),
    DeleteNote(String),
    DeleteTask(String),
    EditNoteSave {
        id: String,
        title: String,
        body: String,
        color: NoteColor,
    },
    EditTaskSave {
        id: String,
        text: String,
        due: Option<String>,
    },
    Reload,
    DetachAndQuit,
}

#[derive(Debug, Clone)]
pub enum TrayCommand {
    AddNote,
    AddTask,
    Reload,
    OpenFolder,
    DetachAndQuit,
    NoteColor { id: String, color: NoteColor },
    NotePin(String),
    NoteDelete(String),
}

#[derive(Debug, Clone)]
pub enum HotkeyCommand {
    NewNote,
}

#[derive(Debug, Clone)]
pub enum AppMessage {
    Mouse(crate::input::MouseEvent),
    Tray(TrayCommand),
    Hotkey(HotkeyCommand),
    Editor(crate::editor::EditorResult),
    SaveDue,
    DateChanged,
    ShellChanged,
    DisplayChanged,
    Quit,
}
