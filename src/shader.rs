//! A small HLSL-like shading language used by the viewport.
//!
//! Materials are plain text and are evaluated on the CPU for every triangle.
//! The language is deliberately tiny: `float3` expressions, a handful of
//! intrinsic functions and swizzles. It is a working shader editor, not a
//! compiler for Unreal material graphs.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

const MAX_SLOTS: usize = 48;

// Built-in input slots. Keeping them at the start of the environment lets the
// parser resolve names to indices once, so evaluation never allocates.
const SLOT_ALBEDO: usize = 0;
const SLOT_NORMAL: usize = 1;
const SLOT_LIGHT_DIR: usize = 2;
const SLOT_VIEW_DIR: usize = 3;
const SLOT_SUN_COLOR: usize = 4;
const SLOT_AMBIENT: usize = 5;
const SLOT_WORLD_POS: usize = 6;
const SLOT_TIME: usize = 7;
const SLOT_ROUGH: usize = 8;
const SLOT_METAL: usize = 9;
const FIRST_USER_SLOT: usize = 10;

const BUILTINS: [(&str, usize); 10] = [
    ("albedo", SLOT_ALBEDO),
    ("normal", SLOT_NORMAL),
    ("light_dir", SLOT_LIGHT_DIR),
    ("view_dir", SLOT_VIEW_DIR),
    ("sun_color", SLOT_SUN_COLOR),
    ("ambient", SLOT_AMBIENT),
    ("world_pos", SLOT_WORLD_POS),
    ("time", SLOT_TIME),
    ("rough", SLOT_ROUGH),
    ("metal", SLOT_METAL),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3(pub [f32; 3]);

impl V3 {
    pub const ZERO: V3 = V3([0.0, 0.0, 0.0]);

    pub const fn splat(value: f32) -> Self {
        V3([value, value, value])
    }

    pub fn dot(self, other: V3) -> f32 {
        self.0[0] * other.0[0] + self.0[1] * other.0[1] + self.0[2] * other.0[2]
    }

    pub fn cross(self, other: V3) -> V3 {
        V3([
            self.0[1] * other.0[2] - self.0[2] * other.0[1],
            self.0[2] * other.0[0] - self.0[0] * other.0[2],
            self.0[0] * other.0[1] - self.0[1] * other.0[0],
        ])
    }

    pub fn length(self) -> f32 {
        self.dot(self).max(0.0).sqrt()
    }

    pub fn normalize(self) -> V3 {
        let length = self.length();
        if length <= 1e-6 {
            V3::ZERO
        } else {
            self * (1.0 / length)
        }
    }

    pub fn saturate(self) -> V3 {
        V3([
            self.0[0].clamp(0.0, 1.0),
            self.0[1].clamp(0.0, 1.0),
            self.0[2].clamp(0.0, 1.0),
        ])
    }

    pub fn map(self, f: impl Fn(f32) -> f32) -> V3 {
        V3([f(self.0[0]), f(self.0[1]), f(self.0[2])])
    }

    pub fn zip(self, other: V3, f: impl Fn(f32, f32) -> f32) -> V3 {
        V3([
            f(self.0[0], other.0[0]),
            f(self.0[1], other.0[1]),
            f(self.0[2], other.0[2]),
        ])
    }

}

impl std::ops::Add for V3 {
    type Output = V3;
    fn add(self, other: V3) -> V3 {
        self.zip(other, |a, b| a + b)
    }
}

impl std::ops::Sub for V3 {
    type Output = V3;
    fn sub(self, other: V3) -> V3 {
        self.zip(other, |a, b| a - b)
    }
}

impl std::ops::Mul for V3 {
    type Output = V3;
    fn mul(self, other: V3) -> V3 {
        self.zip(other, |a, b| a * b)
    }
}

impl std::ops::Div for V3 {
    type Output = V3;
    fn div(self, other: V3) -> V3 {
        self.zip(other, |a, b| a / b)
    }
}

impl std::ops::Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, scalar: f32) -> V3 {
        V3([self.0[0] * scalar, self.0[1] * scalar, self.0[2] * scalar])
    }
}

impl std::ops::Div<f32> for V3 {
    type Output = V3;
    fn div(self, scalar: f32) -> V3 {
        V3([self.0[0] / scalar, self.0[1] / scalar, self.0[2] / scalar])
    }
}

impl std::ops::Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        V3([-self.0[0], -self.0[1], -self.0[2]])
    }
}

/// Everything the shading language can read about a single triangle.
#[derive(Clone, Copy, Debug)]
pub struct ShadeCtx {
    pub albedo: V3,
    pub normal: V3,
    pub light_dir: V3,
    pub view_dir: V3,
    pub sun_color: V3,
    pub ambient: V3,
    pub world_pos: V3,
    pub time: f32,
    pub rough: f32,
    pub metal: f32,
}

impl Default for ShadeCtx {
    fn default() -> Self {
        Self {
            albedo: V3::splat(0.7),
            normal: V3([0.0, 1.0, 0.0]),
            light_dir: V3([0.0, 1.0, 0.0]),
            view_dir: V3([0.0, 0.0, 1.0]),
            sun_color: V3::splat(0.8),
            ambient: V3::splat(0.2),
            world_pos: V3::ZERO,
            time: 0.0,
            rough: 0.5,
            metal: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Material {
    pub name: String,
    pub source: String,
}

impl Material {
    pub fn new(name: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source: source.into(),
        }
    }

    pub fn compile(&self) -> Result<Program, String> {
        Program::compile(&self.source)
    }
}

pub const DEFAULT_SOURCE: &str = "\
// rustreal shading language (HLSL subset)
// inputs: albedo normal light_dir view_dir sun_color ambient world_pos time rough metal
// output: assign to color
float3 lit = albedo * (ambient + sun_color * saturate(dot(normal, light_dir)));
color = lit;
";

pub const UNLIT_SOURCE: &str = "\
// flat colour, no lighting
color = albedo;
";

pub const CHECKER_SOURCE: &str = "\
// procedural checker pattern from world position
float3 cells = fract(world_pos * 0.5);
float3 pattern = step(0.5, cells);
color = albedo * (0.45 + 0.55 * pattern) * (ambient + sun_color);
";

pub const RIM_SOURCE: &str = "\
// rim light around the silhouette
float3 rim = pow(1.0 - saturate(abs(dot(normal, view_dir))), 2.0);
color = albedo * (ambient + sun_color) + rim * float3(0.35, 0.5, 0.9);
";

pub fn default_materials() -> Vec<Material> {
    vec![
        Material::new("Default Lit", DEFAULT_SOURCE),
        Material::new("Unlit", UNLIT_SOURCE),
        Material::new("Checker", CHECKER_SOURCE),
        Material::new("Rim Light", RIM_SOURCE),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Func {
    Dot,
    Cross,
    Normalize,
    Length,
    Abs,
    Saturate,
    Clamp,
    Min,
    Max,
    Pow,
    Mix,
    Floor,
    Ceil,
    Fract,
    Sqrt,
    Sin,
    Cos,
    Step,
    Smoothstep,
    Make3,
    Scalar,
}

impl Func {
    fn from_name(name: &str) -> Option<Func> {
        Some(match name {
            "dot" => Func::Dot,
            "cross" => Func::Cross,
            "normalize" => Func::Normalize,
            "length" => Func::Length,
            "abs" => Func::Abs,
            "saturate" => Func::Saturate,
            "clamp" => Func::Clamp,
            "min" => Func::Min,
            "max" => Func::Max,
            "pow" => Func::Pow,
            "mix" | "lerp" => Func::Mix,
            "floor" => Func::Floor,
            "ceil" => Func::Ceil,
            "fract" | "frac" => Func::Fract,
            "sqrt" => Func::Sqrt,
            "sin" => Func::Sin,
            "cos" => Func::Cos,
            "step" => Func::Step,
            "smoothstep" => Func::Smoothstep,
            "float3" | "vec3" => Func::Make3,
            "float" | "vec1" => Func::Scalar,
            _ => return None,
        })
    }

    fn arity(self) -> usize {
        match self {
            Func::Dot
            | Func::Cross
            | Func::Min
            | Func::Max
            | Func::Pow
            | Func::Step => 2,
            Func::Clamp | Func::Mix | Func::Smoothstep | Func::Make3 => 3,
            _ => 1,
        }
    }
}

#[derive(Clone, Debug)]
enum Expr {
    Const(V3),
    Slot(usize),
    Swizzle(Box<Expr>, [usize; 3]),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

#[derive(Clone, Debug)]
pub struct Program {
    statements: Vec<(usize, Expr)>,
    output: usize,
}

impl Program {
    pub fn compile(source: &str) -> Result<Self, String> {
        let tokens = lex(source)?;
        let mut parser = Parser {
            tokens,
            pos: 0,
            vars: HashMap::new(),
            slots: FIRST_USER_SLOT,
            output: None,
        };
        for (name, slot) in BUILTINS {
            parser.vars.insert(name.to_string(), slot);
        }
        let statements = parser.parse_program()?;
        let output = match parser.output {
            Some(slot) => slot,
            None => return Err("shader has no output: assign to `color`".to_string()),
        };
        Ok(Self {
            statements,
            output,
        })
    }

    pub fn eval(&self, ctx: &ShadeCtx) -> V3 {
        let mut env = [V3::ZERO; MAX_SLOTS];
        env[SLOT_ALBEDO] = ctx.albedo;
        env[SLOT_NORMAL] = ctx.normal;
        env[SLOT_LIGHT_DIR] = ctx.light_dir;
        env[SLOT_VIEW_DIR] = ctx.view_dir;
        env[SLOT_SUN_COLOR] = ctx.sun_color;
        env[SLOT_AMBIENT] = ctx.ambient;
        env[SLOT_WORLD_POS] = ctx.world_pos;
        env[SLOT_TIME] = V3::splat(ctx.time);
        env[SLOT_ROUGH] = V3::splat(ctx.rough);
        env[SLOT_METAL] = V3::splat(ctx.metal);
        for (slot, expr) in &self.statements {
            env[*slot] = eval(expr, &env);
        }
        env[self.output]
    }
}

fn eval(expr: &Expr, env: &[V3; MAX_SLOTS]) -> V3 {
    match expr {
        Expr::Const(value) => *value,
        Expr::Slot(slot) => env[(*slot).min(MAX_SLOTS - 1)],
        Expr::Swizzle(inner, lanes) => {
            let value = eval(inner, env);
            V3([value.0[lanes[0]], value.0[lanes[1]], value.0[lanes[2]]])
        }
        Expr::Neg(inner) => -eval(inner, env),
        Expr::Bin(op, a, b) => {
            let (a, b) = (eval(a, env), eval(b, env));
            match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => a.zip(b, |x, y| if y.abs() < 1e-9 { 0.0 } else { x / y }),
            }
        }
        Expr::Call(func, args) => {
            let args: Vec<V3> = args.iter().map(|arg| eval(arg, env)).collect();
            match func {
                Func::Dot => V3::splat(args[0].dot(args[1])),
                Func::Cross => args[0].cross(args[1]),
                Func::Normalize => args[0].normalize(),
                Func::Length => V3::splat(args[0].length()),
                Func::Abs => args[0].map(f32::abs),
                Func::Saturate => args[0].saturate(),
                Func::Clamp => args[0].zip(args[1], |x, lo| x.max(lo)).zip(args[2], |x, hi| x.min(hi)),
                Func::Min => args[0].zip(args[1], f32::min),
                Func::Max => args[0].zip(args[1], f32::max),
                Func::Pow => args[0].zip(args[1], |x, p| x.max(0.0).powf(p)),
                Func::Mix => args[0] + (args[1] - args[0]) * args[2],
                Func::Floor => args[0].map(f32::floor),
                Func::Ceil => args[0].map(f32::ceil),
                Func::Fract => args[0].map(|x| x - x.floor()),
                Func::Sqrt => args[0].map(|x| x.max(0.0).sqrt()),
                Func::Sin => args[0].map(f32::sin),
                Func::Cos => args[0].map(f32::cos),
                Func::Step => args[1].zip(args[0], |x, edge| if x >= edge { 1.0 } else { 0.0 }),
                Func::Smoothstep => {
                    let t = (args[2] - args[0]) / (args[1] - args[0]).map(|x| x.max(1e-6));
                    t.saturate().map(|x| x * x * (3.0 - 2.0 * x))
                }
                Func::Make3 => V3([args[0].0[0], args[1].0[0], args[2].0[0]]),
                Func::Scalar => V3::splat(args[0].0[0]),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f32),
    Ident(String),
    Punct(char),
}

struct Lexer {
    tokens: Vec<(Token, usize)>,
    line: usize,
}

fn lex(source: &str) -> Result<Vec<(Token, usize)>, String> {
    let mut lexer = Lexer {
        tokens: Vec::new(),
        line: 1,
    };
    let chars: Vec<char> = source.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '\n' {
            lexer.line += 1;
            index += 1;
            continue;
        }
        if c.is_whitespace() {
            index += 1;
            continue;
        }
        if c == '/' && chars.get(index + 1) == Some(&'/') {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if c == '#' {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if c == '/' && chars.get(index + 1) == Some(&'*') {
            index += 2;
            while index < chars.len() && !(chars[index] == '*' && chars.get(index + 1) == Some(&'/'))
            {
                if chars[index] == '\n' {
                    lexer.line += 1;
                }
                index += 1;
            }
            index += 2;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(index + 1).is_some_and(|n| n.is_ascii_digit()))
        {
            let start = index;
            while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '.') {
                index += 1;
            }
            let text: String = chars[start..index].iter().collect();
            let value = text
                .parse::<f32>()
                .map_err(|_| format!("line {}: bad number `{text}`", lexer.line))?;
            lexer.tokens.push((Token::Number(value), lexer.line));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = index;
            while index < chars.len()
                && (chars[index].is_alphanumeric() || chars[index] == '_')
            {
                index += 1;
            }
            let text: String = chars[start..index].iter().collect();
            lexer.tokens.push((Token::Ident(text), lexer.line));
            continue;
        }
        if "()+-*/=.,;".contains(c) {
            lexer.tokens.push((Token::Punct(c), lexer.line));
            index += 1;
            continue;
        }
        return Err(format!("line {}: unexpected character `{c}`", lexer.line));
    }
    Ok(lexer.tokens)
}

struct Parser {
    tokens: Vec<(Token, usize)>,
    pos: usize,
    vars: HashMap<String, usize>,
    slots: usize,
    output: Option<usize>,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|(token, _)| token)
    }

    fn line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .map(|(_, line)| *line)
            .or_else(|| self.tokens.last().map(|(_, line)| *line))
            .unwrap_or(1)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.peek().cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn eat(&mut self, punct: char) -> bool {
        if self.peek() == Some(&Token::Punct(punct)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, punct: char) -> Result<(), String> {
        if self.eat(punct) {
            Ok(())
        } else {
            Err(format!(
                "line {}: expected `{punct}`, found {:?}",
                self.line(),
                self.peek()
            ))
        }
    }

    fn slot_for(&mut self, name: &str) -> Result<usize, String> {
        if let Some(slot) = self.vars.get(name) {
            return Ok(*slot);
        }
        if self.slots >= MAX_SLOTS {
            return Err("too many variables (48 max)".to_string());
        }
        let slot = self.slots;
        self.slots += 1;
        self.vars.insert(name.to_string(), slot);
        Ok(slot)
    }

    fn parse_program(&mut self) -> Result<Vec<(usize, Expr)>, String> {
        let mut statements = Vec::new();
        while self.pos < self.tokens.len() {
            if self.eat(';') {
                continue;
            }
            let mut name = match self.next() {
                Some(Token::Ident(name)) => name,
                other => {
                    return Err(format!(
                        "line {}: expected a variable name, found {:?}",
                        self.line(),
                        other
                    ))
                }
            };
            if matches!(name.as_str(), "float" | "float3" | "float2" | "vec3" | "half") {
                name = match self.next() {
                    Some(Token::Ident(name)) => name,
                    other => {
                        return Err(format!(
                            "line {}: expected a name after `{name}`, found {:?}",
                            self.line(),
                            other
                        ))
                    }
                };
            }
            self.expect('=')?;
            let value = self.parse_expr()?;
            self.eat(';');
            let slot = self.slot_for(&name)?;
            if name == "color" {
                self.output = Some(slot);
            }
            statements.push((slot, value));
        }
        Ok(statements)
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_term()?;
        loop {
            let op = match self.peek() {
                Some(Token::Punct('+')) => BinOp::Add,
                Some(Token::Punct('-')) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_term()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Punct('*')) => BinOp::Mul,
                Some(Token::Punct('/')) => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_unary()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.eat('-') {
            let inner = self.parse_unary()?;
            return Ok(Expr::Neg(Box::new(inner)));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        while self.eat('.') {
            let Some(Token::Ident(part)) = self.peek().cloned() else {
                return Err(format!("line {}: expected a swizzle after `.`", self.line()));
            };
            self.pos += 1;
            let mut lanes = [0usize; 3];
            let mut count = 0;
            for ch in part.chars() {
                let lane = match ch {
                    'x' | 'r' => 0,
                    'y' | 'g' => 1,
                    'z' | 'b' => 2,
                    _ => return Err(format!("line {}: bad swizzle `.{part}`", self.line())),
                };
                if count >= 3 {
                    return Err(format!("line {}: swizzle `.{part}` is too long", self.line()));
                }
                lanes[count] = lane;
                count += 1;
            }
            match count {
                1 => {
                    let lane = lanes[0];
                    expr = Expr::Swizzle(Box::new(expr), [lane, lane, lane]);
                }
                2 => expr = Expr::Swizzle(Box::new(expr), [lanes[0], lanes[1], 0]),
                3 => expr = Expr::Swizzle(Box::new(expr), lanes),
                _ => return Err(format!("line {}: empty swizzle", self.line())),
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(value)) => Ok(Expr::Const(V3::splat(value))),
            Some(Token::Punct('(')) => {
                let inner = self.parse_expr()?;
                self.expect(')')?;
                Ok(inner)
            }
            Some(Token::Ident(name)) => {
                if self.eat('(') {
                    let func = Func::from_name(&name).ok_or_else(|| {
                        format!("line {}: unknown function `{name}`", self.line())
                    })?;
                    let mut args = Vec::new();
                    if !self.eat(')') {
                        loop {
                            args.push(self.parse_expr()?);
                            if self.eat(',') {
                                continue;
                            }
                            self.expect(')')?;
                            break;
                        }
                    }
                    if args.len() != func.arity() {
                        return Err(format!(
                            "line {}: `{name}` takes {} argument(s), got {}",
                            self.line(),
                            func.arity(),
                            args.len()
                        ));
                    }
                    Ok(Expr::Call(func, args))
                } else if let Some(slot) = self.vars.get(&name) {
                    Ok(Expr::Slot(*slot))
                } else {
                    Err(format!(
                        "line {}: `{name}` is used before it is declared",
                        self.line()
                    ))
                }
            }
            other => Err(format!(
                "line {}: unexpected token {:?}",
                self.line(),
                other
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> ShadeCtx {
        ShadeCtx {
            albedo: V3([0.5, 0.25, 0.1]),
            normal: V3([0.0, 1.0, 0.0]),
            light_dir: V3([0.0, 1.0, 0.0]),
            view_dir: V3([0.0, 0.0, 1.0]),
            sun_color: V3::splat(1.0),
            ambient: V3::splat(0.0),
            world_pos: V3::ZERO,
            time: 0.0,
            rough: 0.5,
            metal: 0.0,
        }
    }

    #[test]
    fn default_material_compiles_and_runs() {
        let material = Material::new("Default Lit", DEFAULT_SOURCE);
        let program = material.compile().expect("default shader compiles");
        let color = program.eval(&ctx());
        assert!((color.0[0] - 0.5).abs() < 1e-4, "{color:?}");
        assert!((color.0[1] - 0.25).abs() < 1e-4);
    }

    #[test]
    fn presets_compile() {
        for material in default_materials() {
            material
                .compile()
                .unwrap_or_else(|err| panic!("{} failed: {err}", material.name));
        }
    }

    #[test]
    fn arithmetic_and_swizzles() {
        let program = Program::compile("color = float3(1.0, 0.5, 0.25) * 2.0 + albedo.yzx;").unwrap();
        let color = program.eval(&ctx());
        assert!((color.0[0] - (2.0 + 0.25)).abs() < 1e-4);
        assert!((color.0[1] - (1.0 + 0.1)).abs() < 1e-4);
        assert!((color.0[2] - (0.5 + 0.5)).abs() < 1e-4);
    }

    #[test]
    fn intrinsics_work() {
        let program = Program::compile(
            "float3 d = saturate(dot(normal, light_dir));\nfloat3 m = mix(albedo, float3(1.0,1.0,1.0), 0.5);\ncolor = m * d;",
        )
        .unwrap();
        let color = program.eval(&ctx());
        assert!((color.0[0] - 0.75).abs() < 1e-4);
    }

    #[test]
    fn reports_errors_with_line_numbers() {
        let err = Program::compile("color = nope;").unwrap_err();
        assert!(err.contains("declared"), "{err}");
        let err = Program::compile("color = frobnicate(1.0);").unwrap_err();
        assert!(err.contains("unknown function"), "{err}");
        let err = Program::compile("float3 x = 1.0;").unwrap_err();
        assert!(err.contains("no output"), "{err}");
        let err = Program::compile("color = dot(1.0);").unwrap_err();
        assert!(err.contains("argument"), "{err}");
    }

    #[test]
    fn comments_are_ignored() {
        let program = Program::compile("// comment\ncolor = albedo; /* trailing */").unwrap();
        assert_eq!(program.eval(&ctx()), ctx().albedo);
    }
}
