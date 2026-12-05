//! C++ script prototype: syntax checking through libclang (`clang-sys`).
//!
//! Project files include UE headers (`CoreMinimal.h`, `AActor`, `GENERATED_BODY`)
//! that are absent from the system, so a temporary folder with stubs is created
//! next to the script. Diagnostics then point at real author errors instead of
//! missing engine headers.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_uint};
use std::path::Path;

use clang_sys::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
    Fatal,
}

impl Severity {
    pub fn label(&self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Fatal => "fatal",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// Loads libclang once (clang-sys runtime mode, no link-time dependency).
pub fn ensure_loaded() -> bool {
    if clang_sys::clang_createIndex::is_loaded() {
        return true;
    }
    clang_sys::load().is_ok()
}

pub fn clang_version() -> String {
    if !ensure_loaded() {
        return "libclang not found".to_string();
    }
    unsafe {
        let text = clang_getClangVersion();
        let value = copy_string(text);
        if value.is_empty() {
            "libclang".to_string()
        } else {
            value
        }
    }
}

/// Checks a source as a standalone translation unit.
pub fn check_source(file_name: &str, code: &str) -> Vec<Diagnostic> {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Script".to_string());
    let dir = std::env::temp_dir()
        .join("rustreal_scripts")
        .join(format!("{}", std::process::id()));
    if std::fs::create_dir_all(dir.join("GameFramework")).is_err() {
        return vec![Diagnostic {
            severity: Severity::Fatal,
            line: 0,
            column: 0,
            message: "Could not create a temporary check folder".to_string(),
        }];
    }
    let _ = std::fs::write(dir.join("CoreMinimal.h"), COREMINIMAL_STUB);
    let _ = std::fs::write(dir.join("GameFramework/Actor.h"), ACTOR_STUB);
    let _ = std::fs::write(dir.join(format!("{stem}.generated.h")), "");
    let source_path = dir.join(format!("{stem}.cpp"));
    if std::fs::write(&source_path, code).is_err() {
        return Vec::new();
    }
    if !ensure_loaded() {
        return vec![Diagnostic {
            severity: Severity::Warning,
            line: 0,
            column: 0,
            message: "libclang unavailable: install LLVM or Command Line Tools".to_string(),
        }];
    }

    unsafe {
        let index = clang_createIndex(0, 0);
        if index.is_null() {
            return vec![Diagnostic {
                severity: Severity::Fatal,
                line: 0,
                column: 0,
                message: "libclang unavailable".to_string(),
            }];
        }
        let Ok(source) = CString::new(source_path.to_string_lossy().as_bytes()) else {
            clang_disposeIndex(index);
            return Vec::new();
        };
        let include_flag = format!("-I{}", dir.to_string_lossy());
        let args: Vec<CString> = vec![
            CString::new("-x").unwrap(),
            CString::new("c++").unwrap(),
            CString::new("-std=c++17").unwrap(),
            CString::new("-fsyntax-only").unwrap(),
            CString::new("-ferror-limit=25").unwrap(),
            CString::new("-Wno-unused-value").unwrap(),
            CString::new("-Wno-unused-variable").unwrap(),
            CString::new(include_flag).unwrap(),
        ];
        let arg_ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();

        let unit = clang_parseTranslationUnit(
            index,
            source.as_ptr(),
            arg_ptrs.as_ptr(),
            arg_ptrs.len() as c_uint as i32,
            std::ptr::null_mut(),
            0,
            CXTranslationUnit_None,
        );
        if unit.is_null() {
            clang_disposeIndex(index);
            return vec![Diagnostic {
                severity: Severity::Fatal,
                line: 0,
                column: 0,
                message: "Could not parse the source file".to_string(),
            }];
        }

        #[allow(non_upper_case_globals)]
        let severity_map = |code: CXDiagnosticSeverity| match code {
            CXDiagnostic_Error => Severity::Error,
            CXDiagnostic_Warning => Severity::Warning,
            CXDiagnostic_Fatal => Severity::Fatal,
            _ => Severity::Note,
        };
        let mut result = Vec::new();
        let count = clang_getNumDiagnostics(unit);
        for i in 0..count {
            let diagnostic = clang_getDiagnostic(unit, i);
            let severity = severity_map(clang_getDiagnosticSeverity(diagnostic));
            let message = copy_string(clang_getDiagnosticSpelling(diagnostic));
            let location = clang_getDiagnosticLocation(diagnostic);
            let mut line = 0;
            let mut column = 0;
            let mut file: CXFile = std::ptr::null_mut();
            let mut offset = 0;
            clang_getFileLocation(location, &mut file, &mut line, &mut column, &mut offset);
            let message = message.replace(&dir.to_string_lossy().to_string(), "");
            result.push(Diagnostic {
                severity,
                line,
                column,
                message,
            });
            clang_disposeDiagnostic(diagnostic);
        }
        clang_disposeTranslationUnit(unit);
        clang_disposeIndex(index);
        result
    }
}

unsafe fn copy_string(value: CXString) -> String {
    unsafe {
        let ptr = clang_getCString(value);
        let text = if ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        };
        clang_disposeString(value);
        text
    }
}

const COREMINIMAL_STUB: &str = r#"
#pragma once
#define GENERATED_BODY() public: typedef AActor Super;
#define UCLASS(...)
#define USTRUCT(...)
#define UPROPERTY(...)
#define UFUNCTION(...)
#define TEXT(x) x
typedef float f32;
typedef int i32;
"#;

const ACTOR_STUB: &str = r#"
#pragma once
class AActor {
public:
    virtual ~AActor() = default;
    virtual void BeginPlay();
    virtual void Tick(float DeltaSeconds);
    virtual void EndPlay();
};
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_syntax_error() {
        if !ensure_loaded() {
            eprintln!("libclang not found — test skipped");
            return;
        }
        let diagnostics = check_source("Demo.cpp", "int main() { int x = ; return 0; }\n");
        assert!(
            diagnostics
                .iter()
                .any(|d| matches!(d.severity, Severity::Error | Severity::Fatal)),
            "expected a syntax error, got: {diagnostics:?}"
        );
    }

    #[test]
    fn accepts_valid_actor() {
        if !ensure_loaded() {
            eprintln!("libclang not found — test skipped");
            return;
        }
        let source = r#"
#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "MyActor.generated.h"

class AMyActor : public AActor
{
    GENERATED_BODY()
public:
    virtual void BeginPlay() override;
};

void AMyActor::BeginPlay()
{
    Super::BeginPlay();
}
"#;
        let diagnostics = check_source("MyActor.cpp", source);
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| matches!(d.severity, Severity::Error | Severity::Fatal))
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }
}
