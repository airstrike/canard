//! What a screen's `update` returns: a task for the runtime and an optional
//! instruction for the parent.

use iced::Task;
use std::fmt;

/// A task for the runtime and an optional instruction for the parent.
#[must_use = "`Action.task` must be returned to the runtime to take effect; normally in your `update` or `new` functions."]
pub struct Action<I, Message> {
    /// The instruction for the parent, if any.
    pub instruction: Option<I>,
    /// The task for the runtime.
    pub task: Task<Message>,
}

impl<I, Message> Action<I, Message> {
    /// Neither a task nor an instruction.
    pub fn none() -> Self {
        Self {
            instruction: None,
            task: Task::none(),
        }
    }

    /// Only an instruction for the parent.
    pub fn instruction(instruction: impl Into<I>) -> Self {
        Self {
            instruction: Some(instruction.into()),
            task: Task::none(),
        }
    }

    /// Only a task for the runtime.
    pub fn task(task: Task<Message>) -> Self {
        Self {
            instruction: None,
            task,
        }
    }

    /// Wrap the messages of the task.
    pub fn map<N>(self, f: impl Fn(Message) -> N + Send + 'static) -> Action<I, N>
    where
        Message: Send + 'static,
        N: Send + 'static,
    {
        Action {
            instruction: self.instruction,
            task: self.task.map(f),
        }
    }

    /// Turn the instruction into another one.
    pub fn map_instruction<N>(self, f: impl Fn(I) -> N + Send + 'static) -> Action<N, Message>
    where
        I: Send + 'static,
        N: Send + 'static,
    {
        Action {
            instruction: self.instruction.map(f),
            task: self.task,
        }
    }

    /// Also run another task. The task that is already here is kept.
    pub fn batch(self, task: Task<Message>) -> Self
    where
        Message: 'static,
    {
        Self {
            instruction: self.instruction,
            task: Task::batch([task, self.task]),
        }
    }

    /// Set the instruction for the parent.
    pub fn with_instruction(mut self, instruction: I) -> Self {
        self.instruction = Some(instruction);
        self
    }
}

impl<I: fmt::Debug, Message> fmt::Debug for Action<I, Message> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Action")
            .field("instruction", &self.instruction)
            .finish()
    }
}

impl<I, Message> From<Task<Message>> for Action<I, Message> {
    fn from(task: Task<Message>) -> Self {
        Self::task(task)
    }
}

impl<T, Message> Action<T, Message> {
    /// Turn the instruction into one of the parent's.
    pub fn into<I>(self) -> Action<I, Message>
    where
        T: Into<I>,
    {
        Action {
            instruction: self.instruction.map(Into::into),
            task: self.task,
        }
    }
}
