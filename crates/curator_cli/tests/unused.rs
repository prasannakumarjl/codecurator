//! `curator unused`: exports, files and dependencies across a small workspace.

use std::process::Command;

use serde_json::Value;

#[test]
fn unused_across_a_workspace() {
    let dir = std::env::temp_dir().join(format!("curator-unused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let w = |p: &str, t: &str| {
        let p = dir.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    w(
        "package.json",
        r#"{ "name": "root", "dependencies": { "react": "1", "left-pad": "1", "babel-plugin-x": "1" } }"#,
    );
    w(
        "babel.config.js",
        "module.exports = { plugins: ['babel-plugin-x'] };\n",
    );
    w(
        "apps/web/package.json",
        r#"{ "name": "web", "dependencies": { "next": "15" } }"#,
    );
    w(
        "apps/web/tsconfig.json",
        r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["./*"] } } }"#,
    );
    w(
        "apps/web/app/page.tsx",
        "import {Button} from '@acme/ui';\nimport {format} from '@/lib/format';\nimport {x} from 'lib/x.js';\nexport default function Page() { return null; }\n",
    );
    w(
        "apps/web/lib/format.ts",
        "export const format = 1;\nexport const parse = 2;\n",
    );
    w(
        "apps/web/lib/x.ts",
        "import React from 'react';\nexport const x = React;\n",
    );
    w("apps/web/lib/orphan.ts", "export const o = 1;\n");
    w(
        "packages/ui/package.json",
        r#"{ "name": "@acme/ui", "main": "dist/index.js" }"#,
    );
    w("packages/ui/src/index.ts", "export * from './Button';\n");
    w(
        "packages/ui/src/Button.tsx",
        "export const Button = 1;\nexport const Unused = 2;\n",
    );

    let out = Command::new(env!("CARGO_BIN_EXE_curator"))
        .args(["unused", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"], serde_json::json!(["apps/web/lib/orphan.ts"]), "{v}");
    assert_eq!(
        v["exports"]["apps/web/lib/format.ts"],
        serde_json::json!(["parse"]),
        "{v}"
    );
    assert_eq!(
        v["exports"]["packages/ui/src/Button.tsx"],
        serde_json::json!(["Unused"]),
        "{v}"
    );
    assert_eq!(v["dependencies"], serde_json::json!(["left-pad"]), "{v}");
    let _ = std::fs::remove_dir_all(&dir);
}
