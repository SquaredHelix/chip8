use std::collections::VecDeque;

pub struct FrameBuffer {
    depth: usize,
    frames: VecDeque<[[bool; 32]; 64]>,
}

impl FrameBuffer {
    pub fn new(depth: usize) -> Self {
        Self {
            depth,
            frames: VecDeque::new(),
        }
    }

    pub fn push(&mut self, frame: &[[bool; 32]; 64]) {
        let frames = &mut self.frames;
        frames.push_back(*frame);
        if frames.len() > self.depth {
            frames.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn squash(&self) -> [[bool; 32]; 64] {
        let frames = &self.frames;
        let mut buffer = [[false; 32]; 64];
        for frame in frames {
            for (y, col) in frame.iter().enumerate() {
                for (x, pixel) in col.iter().enumerate() {
                    if *pixel {
                        buffer[y][x] = true;
                    }
                }
            }
        }
        buffer
    }
}
