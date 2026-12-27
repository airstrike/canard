//! Starting the application, its tasks and subscriptions, and the events of
//! the keyboard, the clipboard and the operating system.

pub mod device;
pub mod menu;
pub mod renderer;
pub mod window;

pub use iced::{
    Result, Subscription, Task, application, clipboard, event, exit, keyboard, task, time,
};
