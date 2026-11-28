/// At most `N` values, in the order they were pushed. Plain data with no
/// padding of its own, so a value that crosses a seam as bytes may hold one.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct List<T, const N: usize> {
    items: [T; N],
    len: u32,
}

impl<T: Copy, const N: usize> List<T, N> {
    const FITS: () = assert!(N <= u32::MAX as usize);

    /// An empty list; `fill` stands in the slots not yet pushed.
    pub const fn new(fill: T) -> Self {
        let () = Self::FITS;
        Self {
            items: [fill; N],
            len: 0,
        }
    }

    /// Push `value`, or say there is no room for it.
    pub fn push(&mut self, value: T) -> bool {
        self.extend(&[value])
    }

    /// Push all of `values`, or none if there is no room for all.
    pub fn extend(&mut self, values: &[T]) -> bool {
        let start = self.len as usize;
        let room = (start.checked_add(values.len()))
            .and_then(|end| Some((u32::try_from(end).ok()?, self.items.get_mut(start..end)?)));
        let Some((end, room)) = room else {
            return false;
        };
        room.copy_from_slice(values);
        self.len = end;
        true
    }

    pub fn as_slice(&self) -> &[T] {
        self.items.get(..self.len as usize).unwrap_or(&[])
    }

    pub const fn clear(&mut self) {
        self.len = 0;
    }
}
