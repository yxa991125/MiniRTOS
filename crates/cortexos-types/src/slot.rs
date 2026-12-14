//! Storage for kernel tables whose empty image must be zero-initialized.

/// Unlike `Option<T>`, the empty tag cannot be a nonzero niche of `T`.
/// Keep ordinary `Option` at the boundary and for transient values.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Slot<T> {
    Empty = 0,
    Occupied(T),
}

impl<T> Slot<T> {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn is_some(&self) -> bool {
        matches!(self, Self::Occupied(_))
    }

    pub fn as_ref(&self) -> Option<&T> {
        match self {
            Self::Empty => None,
            Self::Occupied(value) => Some(value),
        }
    }

    pub fn as_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Empty => None,
            Self::Occupied(value) => Some(value),
        }
    }

    pub fn get(&self) -> Option<T>
    where
        T: Copy,
    {
        self.as_ref().copied()
    }

    pub fn take(&mut self) -> Option<T> {
        match core::mem::replace(self, Self::Empty) {
            Self::Empty => None,
            Self::Occupied(value) => Some(value),
        }
    }
}
