use std::collections::HashSet;

use rand::RngExt;
use rand::rngs::ThreadRng;

use crate::buffer::FrameBuffer;

pub struct Chip {
    canvas: [[bool; 32]; 64],
    pub frame_buffer: FrameBuffer,
    pub memory: [u8; 4096],
    pc: u16,
    delay_timer: u8,
    pub sound_timer: u8,
    i_reg: u16,
    v_reg: [u8; 16],
    stack: Vec<u16>,
    rng: ThreadRng,
    pressed_keys: HashSet<u8>,
    lifted_keys: HashSet<u8>,
    pub running: bool,
}

impl Chip {
    pub fn new() -> Self {
        // Font
        let mut memory = [0u8; 4096];
        memory[0x50..0xA0].copy_from_slice(&[
            0xF0, 0x90, 0x90, 0x90, 0xF0, // 0
            0x20, 0x60, 0x20, 0x20, 0x70, // 1
            0xF0, 0x10, 0xF0, 0x80, 0xF0, // 2
            0xF0, 0x10, 0xF0, 0x10, 0xF0, // 3
            0x90, 0x90, 0xF0, 0x10, 0x10, // 4
            0xF0, 0x80, 0xF0, 0x10, 0xF0, // 5
            0xF0, 0x80, 0xF0, 0x90, 0xF0, // 6
            0xF0, 0x10, 0x20, 0x40, 0x40, // 7
            0xF0, 0x90, 0xF0, 0x90, 0xF0, // 8
            0xF0, 0x90, 0xF0, 0x10, 0xF0, // 9
            0xF0, 0x90, 0xF0, 0x90, 0x90, // A
            0xE0, 0x90, 0xE0, 0x90, 0xE0, // B
            0xF0, 0x80, 0x80, 0x80, 0xF0, // C
            0xE0, 0x90, 0x90, 0x90, 0xE0, // D
            0xF0, 0x80, 0xF0, 0x80, 0xF0, // E
            0xF0, 0x80, 0xF0, 0x80, 0x80, // F
        ]);
        Self {
            canvas: [[false; 32]; 64],
            frame_buffer: FrameBuffer::new(2),
            memory,
            pc: 0x200,
            delay_timer: 0,
            sound_timer: 0,
            i_reg: 0,
            v_reg: [0u8; 16],
            stack: Vec::new(),
            rng: rand::rng(),
            pressed_keys: HashSet::new(),
            lifted_keys: HashSet::new(),
            running: false,
        }
    }

    pub fn execute(&mut self, instruction: u16) {
        let [high, low] = instruction.to_be_bytes();
        let (n1, n2, n3, n4) = (
            (high & 0xF0) >> 4,
            high & 0x0F,
            (low & 0xF0) >> 4,
            low & 0x0F,
        );

        match (n1, n2, n3, n4) {
            // Nop
            (0x0, 0x0, 0x0, 0x0) => {}

            // Clear screen
            (0x0, 0x0, 0xE, 0x0) => {
                self.canvas = [[false; 32]; 64];
                self.frame_buffer.clear();
            }

            // Return from subroutine
            (0x0, 0x0, 0xE, 0xE) => {
                self.pc = self.stack.pop().unwrap();
            }

            // _NNN shaped operations
            (op @ (0x1..=0x2 | 0xA..=0xB), n2, n3, n4) => {
                let (n2, n3, n4) = (n2 as u16, n3 as u16, n4 as u16);
                let nnn: u16 = (n2 << 8) | (n3 << 4) | n4;
                match op {
                    0x1 => self.pc = nnn, // Jump to address 0xNNN
                    0x2 => {
                        // Call 0xNNN
                        self.stack.push(self.pc);
                        self.pc = nnn;
                    }
                    0xA => self.i_reg = nnn,                     // I = 0xNNN
                    0xB => self.pc = nnn + self.v_reg[0] as u16, // Jump to V0 + 0xNNN
                    _ => unreachable!(),
                }
            }

            // _XNN shaped operations
            (op @ (0x3..=4 | 0x6..=0x7 | 0xC), x, n3, n4) => {
                let (x, nn) = (x as usize, (n3 << 4) | n4);
                match op {
                    0x3 => self.pc += if self.v_reg[x] == nn { 2 } else { 0 }, // Skip if VX == 0xNN
                    0x4 => self.pc += if self.v_reg[x] != nn { 2 } else { 0 }, // Skip if VX != 0xNN
                    0x6 => self.v_reg[x] = nn,                                 // VX = 0xNN
                    0x7 => self.v_reg[x] = self.v_reg[x].overflowing_add(nn).0, // VX += 0xNN
                    0xC => self.v_reg[x] = self.rng.random::<u8>() & nn,       // VX = rand() & 0xNN
                    _ => unreachable!(),
                }
            }

            // _XY_ shaped operations
            (op @ (0x5 | 0x9), x, y, 0x0) => {
                let (x, y) = (x as usize, y as usize);
                match op {
                    0x5 => self.pc += if self.v_reg[x] == self.v_reg[y] { 2 } else { 0 }, // Skip if VX == VY
                    0x9 => self.pc += if self.v_reg[x] != self.v_reg[y] { 2 } else { 0 }, // Skip if VX != VY
                    _ => unreachable!(),
                }
            }

            // _XYN shaped operations
            (_op @ 0xD, x, y, n) => {
                // Draw sprite at (VX, VY)
                self.v_reg[0xF] = 0;
                let (x, y, n) = (
                    (self.v_reg[x as usize] % 64) as usize,
                    (self.v_reg[y as usize] % 32) as usize,
                    n as u16,
                );
                let sprite_data = &self.memory[self.i_reg as usize..(self.i_reg + n) as usize];

                for (i, byte) in sprite_data.iter().enumerate() {
                    let bits = byte.get_bits();
                    for (i2, bit) in bits.iter().enumerate() {
                        if self.canvas[(x + i2) % 64][(y + i) % 32] && *bit {
                            self.v_reg[0xF] = 1;
                        }
                        self.canvas[(x + i2) % 64][(y + i) % 32] ^= *bit;
                    }
                }
            }

            // _X__ shaped operations
            (op1 @ (0xE | 0xF), x, op2, op3) => {
                let x = x as usize;
                match op1 {
                    0xE => {
                        let i = self.v_reg[x];
                        match (op2, op3) {
                            (0x9, 0xE) => {
                                self.pc += if self.pressed_keys.contains(&i) { 2 } else { 0 }
                            } // Skip if key index in VX is pressed
                            (0xA, 0x1) => {
                                self.pc += if !self.pressed_keys.contains(&i) {
                                    2
                                } else {
                                    0
                                }
                            } // Skip if key index isn't VX is pressed
                            _ => {}
                        }
                    }
                    0xF => {
                        match (op2, op3) {
                            (0x0, 0x7) => self.v_reg[x as usize] = self.delay_timer, // VX = Delay Timer
                            (0x0, 0xA) => {
                                // Waits for key press, stores index in VX
                                if self.lifted_keys.len() > 0 {
                                    self.v_reg[x] = *self.lifted_keys.iter().next().unwrap();
                                } else {
                                    self.pc -= 2;
                                }
                            }
                            (0x1, 0x5) => self.delay_timer = self.v_reg[x], // Delay Timer = VX
                            (0x1, 0x8) => self.sound_timer = self.v_reg[x], // Sound Timer = VX
                            (0x1, 0xE) => self.i_reg += self.v_reg[x] as u16, // I += VX
                            (0x2, 0x9) => self.i_reg = (0x50 + self.v_reg[x] * 5) as u16, // Set I to address of font character in VX
                            (0x3, 0x3) => {
                                // Stores BCD encoding of VX into I
                                let d = self.v_reg[x];
                                let decimals = [d / 100, (d / 10) % 10, d % 10];
                                for (i, decimal) in decimals.iter().enumerate() {
                                    self.memory[self.i_reg as usize + i] = *decimal;
                                }
                            }
                            (0x5, 0x5) => {
                                // Stores V0 thru VX into RAM address starting at I
                                for i in 0..=x {
                                    self.memory[self.i_reg as usize + i as usize] =
                                        self.v_reg[i as usize];
                                }
                            }
                            (0x6, 0x5) => {
                                // Fills V0 thru VX with RAM values starting at address in I
                                for i in 0..=x {
                                    self.v_reg[i as usize] =
                                        self.memory[self.i_reg as usize + i as usize];
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => unreachable!(),
                }
            }

            // Arithmetic operations that do not overflow
            (0x8, x, y, op @ 0x0..=0x3) => {
                let (x, y) = (x as usize, y as usize);
                match op {
                    0x0 => self.v_reg[x] = self.v_reg[y],
                    0x1 => self.v_reg[x] |= self.v_reg[y],
                    0x2 => self.v_reg[x] &= self.v_reg[y],
                    0x3 => self.v_reg[x] ^= self.v_reg[y],
                    _ => unreachable!(),
                }
                self.v_reg[0xF] = 0;
            }

            // Arithmetic operations that can overflow / drop bits
            (0x8, x, y, op @ (0x4..=0x7 | 0xE)) => {
                let (x, y) = (x as usize, y as usize);
                match op {
                    0x4 => {
                        let (result, carry) = self.v_reg[x].overflowing_add(self.v_reg[y]);
                        self.v_reg[x] = result;
                        self.v_reg[0xF] = if carry { 1 } else { 0 };
                    }
                    0x5 => {
                        let (result, borrow) = self.v_reg[x].overflowing_sub(self.v_reg[y]);
                        self.v_reg[x] = result;
                        self.v_reg[0xF] = if borrow { 0 } else { 1 };
                    }
                    0x6 => {
                        self.v_reg[x] = self.v_reg[y];
                        let dropped = self.v_reg[x] & 1;
                        self.v_reg[x] = self.v_reg[x].overflowing_shr(1).0;
                        self.v_reg[0xF] = dropped;
                    }
                    0x7 => {
                        let (result, borrow) = self.v_reg[y].overflowing_sub(self.v_reg[x]);
                        self.v_reg[x] = result;
                        self.v_reg[0xF] = if borrow { 0 } else { 1 };
                    }
                    0xE => {
                        self.v_reg[x] = self.v_reg[y];
                        let dropped = self.v_reg[x] >> 7;
                        self.v_reg[x] = self.v_reg[x].overflowing_shl(1).0;
                        self.v_reg[0xF] = dropped;
                    }
                    _ => unreachable!(),
                }
            }

            _ => {}
        }
    }

    pub fn key_down(&mut self, key: u8) {
        self.pressed_keys.insert(key);
    }

    pub fn key_up(&mut self, key: u8) {
        self.lifted_keys.insert(key);
    }

    pub fn fetch(&mut self) {
        if !self.running {
            return;
        }

        let instruction_a = self.memory[self.pc as usize];
        let instruction_b = self.memory[(self.pc + 1) as usize];
        let instruction: u16 = (instruction_a as u16) << 8 | instruction_b as u16;
        for key in self.lifted_keys.iter() {
            self.pressed_keys.remove(&key);
        }

        self.pc += 2;
        self.execute(instruction);
        self.frame_buffer.push(&self.canvas);
        self.lifted_keys.clear();
    }

    pub fn tick_delay(&mut self) {
        if self.delay_timer > 0 {
            self.delay_timer -= 1;
        }
    }

    pub fn tick_audio(&mut self) {
        if self.sound_timer > 0 {
            self.sound_timer -= 1;
        }
    }
}

trait Bits {
    fn get_bits(&self) -> [bool; 8];
}

impl Bits for u8 {
    fn get_bits(&self) -> [bool; 8] {
        let mut array = [false; 8];
        for i in 0..=7 {
            array[i] = (self >> 7 - i & 1) == 1;
        }
        array
    }
}
