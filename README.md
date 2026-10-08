# Robo

ロボットプログラミングのためのプログラミング言語です。Rust製の字句解析器・構文解析器・インタプリタと、実機なしで実行できる2Dシミュレータを備えています。

```text
let side = 1;
speed(0.5);
repeat 4 {
    move(side);
    turn(90);
}
wait(1);
print("Square complete!");
```

このプログラムは1辺1メートルの四角形を走り、元の位置・向きに戻ります。移動8秒と待機1秒で、シミュレーション上の経過時間は9秒です。

## 実行する

Rust 1.99.0とCのリンカが必要です。Rustのバージョンは `rust-toolchain.toml` に固定しています。外部Rustクレートや追加サービスは不要です。

このクラウド環境では、各シェルで最初に以下を実行します。

```bash
export RUSTUP_HOME=/workspace/.robo-lang-tools/rustup
export CARGO_HOME=/workspace/.robo-lang-tools/cargo
export PATH="$CARGO_HOME/bin:$PATH"
cd /workspace/robo-lang
```

ローカル環境では、Rustを通常の方法でインストールし、このリポジトリのディレクトリで実行してください。

```bash
cargo run --locked --offline -- examples/square.robo
cargo run --locked --offline -- examples/spiral.robo
cargo run --locked --offline -- examples/patrol.robo
cargo run --locked --offline -- examples/adaptive.robo
cargo run --locked --offline -- examples/functions.robo
```

四角形の例の最後の出力は以下です。移動・旋回・待機ごとの状態も表示されます。

```text
Square complete!
final: x=0.000 y=0.000 heading=0.000 time=9.000 steps=17
```

リリース版のCLIを使う場合:

```bash
cargo build --release --locked --offline
./target/release/robo examples/square.robo
./target/release/robo --check examples/square.robo
printf 'move(2); turn(90); move(1);\n' | ./target/release/robo -
./target/release/robo --max-steps 1000 examples/patrol.robo
```

`--check` は構文・変数の定義・数値と真偽値の型を検査します。計算や移動は実行しないため、速度の値やゼロ除算などの実行時エラーは通常実行で検出します。エラーは `入力名:行:列: 内容` の形で標準エラーに表示し、終了コード1を返します。成功時は終了コード0です。

## 言語の使い方

| 機能 | 例 | 意味 |
| --- | --- | --- |
| 変数定義 | `let distance = 2;` | 数値変数を定義 |
| 代入 | `distance = distance + 1;` | 定義済みの変数を更新 |
| 計算 | `move((2 + 3) * 0.5);` | `+ - * /`、括弧、単項 `+ -` |
| 条件分岐 | `if distance > 1 { move(1); } else { wait(1); }` | 条件に応じて動作を選択 |
| 比較 | `distance >= 1` | `< <= > >= == !=` で比較 |
| 論理演算 | `enabled && distance < 2` | `&&`、`||`、`!` |
| 繰り返し | `repeat 4 { move(1); }` | 指定回数、ブロックを実行 |
| 関数 | `fn square(side: number) { ... }` | 引数を受け取る処理を定義 |
| 戻り値 | `fn double(x: number) -> number { return x * 2; }` | 計算結果を返す |
| 移動 | `move(1);` | 現在の向きへ1メートル。負の値なら後退 |
| 旋回 | `turn(90);` | 反時計回りに90度。負の値なら時計回り |
| 速度 | `speed(0.5);` | 毎秒0.5メートル。正の値が必要 |
| 待機 | `wait(1);` | シミュレーション時間を1秒進める |
| 表示 | `print(distance);` | 数値を表示 |
| 文字列表示 | `print("完了");` | 文字列を表示 |
| コメント | `// 前進する` | 行末までをコメントにする |

文の末尾には `;` が必要です。`repeat`、`if`、`fn` の閉じ括弧の後には付けません。

変数には数値または真偽値（`true`、`false`）を保持できます。型は定義時に決まり、違う型の値は代入できません。繰り返しの中で定義した変数はそのブロックだけで使え、毎回作り直されます。外側の変数への代入は次の繰り返しにも引き継がれます。同じスコープでの変数の二重定義は禁止です。繰り返し回数は開始時に一度だけ評価します。

```text
let distance = 0.5;
repeat 3 {
    move(distance);
    distance = distance + 0.5;
}
print(distance); // 2
```

数値は有限な倍精度浮動小数点数です。`1`、`0.25`、`1e-3` の表記に対応します。変数名は英字または `_` から始め、続きには数字も使えます。`let`、`repeat`、`if`、`else`、`true`、`false`、`fn`、`return` は予約語です。文字列は `print` の引数だけで使え、Unicodeと `\n`、`\t`、`\"`、`\\` のエスケープに対応します。

## 条件分岐と真偽値

```text
let distance = 2;
let enabled = true;
if enabled && distance > 1 {
    speed(1);
    move(distance);
} else if distance == 1 {
    move(1);
} else {
    wait(0.5);
}
print(enabled); // true
```

条件には真偽値が必要です。数値を暗黙に真偽値に変換しません。移動・速度・待機・旋回の引数と繰り返し回数には数値が必要です。`print` は数値・真偽値・直接指定した文字列を表示できます。

`else` は省略でき、`else if` で複数の条件を指定できます。選ばれた分岐だけを実行します。各分岐の変数はそのブロックの中でのみ使え、外側の変数を更新する代入はブロックの終了後も残ります。実行しない分岐も構文・変数・型の検査を受けます。

演算の優先順位は、高い順に単項 `+ - !`、`* /`、`+ -`、`< <= > >=`、`== !=`、`&&`、`||` です。`&&` と `||` は短絡評価を行い、左辺で結果が決まった場合は右辺を実行しません。`1 < x < 3` のような比較の連結には対応せず、`1 < x && x < 3` と書きます。大小比較は数値同士、等価比較は同じ型同士で行います。数値の等価比較は浮動小数点数の厳密な比較です。

## ユーザー定義関数

処理を名前と引数でまとめて再利用できます。引数の型は `number` または `bool` を指定します。返す値がある場合は `-> number` または `-> bool` を指定します。

```text
fn doubled(value: number) -> number {
    return value * 2;
}

fn square(side: number, clockwise: bool) {
    let angle = 90;
    if clockwise {
        angle = -90;
    }
    repeat 4 {
        move(side);
        turn(angle);
    }
}

speed(0.5);
square(doubled(0.5), false);
square(0.5, true);
```

この例では関数を使って2つの四角形を走り、原点に戻ります。シミュレーション時間は12秒です。実行可能な例は `examples/functions.robo` にあります。

- 関数定義はプログラムの最上位に置きます。呼び出しより後に定義しても使用できます。
- 引数は左から右に一度ずつ評価し、値をコピーして渡します。関数内で引数を変更しても呼び出し元の変数には影響しません。
- 関数は引数と関数内の変数を使います。外側や呼び出し元の変数を暗黙には参照せず、必要な値を引数で渡します。ロボットの状態と実行予算は呼び出し間で共有します。
- 戻り値の型を省略した関数は値を返しません。`return;` で早く処理を終えられます。
- 戻り値を持つ関数は全ての経路で `return 値;` が必要です。`if` の両分岐が値を返す場合は認められます。繰り返しの中の `return` だけでは、必ず実行されると判断しません。
- `return` は関数全体を終了し、内側の繰り返しや条件分岐も抜けます。
- 自分自身や別の関数を再帰的に呼べます。実行予算・呼び出し深さ・実行時の入れ子の上限で、過大な実行を停止します。
- 引数の個数・型、戻り値の型、重複定義、未定義の関数は `--check` でも検査します。呼ばれない関数の本体も検査します。
- 組み込みコマンドの名前では関数を定義できません。関数は現在、数値と真偽値のみを受け取り、返します。

## シミュレータのモデル

初期位置は `(0, 0)` メートル、向きはX軸の正方向（0度）、速度は毎秒1メートルです。Y軸の正方向は90度です。移動時間は距離の絶対値を速度で割った値です。旋回は瞬時に完了するモデルで、待機は実際にスリープせずシミュレーション時間を進めます。

最終状態と操作ログは小数点以下3桁で表示します。内部計算は丸めずに行います。`steps` は実行した文、繰り返しの各反復、ユーザー定義関数の各呼び出しの合計です。関数呼び出し文は文と呼び出しで2ステップを消費し、式の中の呼び出しも実行予算を消費します。関数の定義そのものはステップを消費しません。空の繰り返しも実行予算を消費します。

標準の実行予算は100,000ステップです。繰り返し回数は0〜1,000,000の整数、ブロックの入れ子は64段、式の深さは128段、トークン数は100,000までです。関数の引数は64個、同時に進行する関数呼び出しは64段までです。関数・ブロック・式を組み合わせた実行時の入れ子も256段に制限しています。ゼロ除算、非有限な計算結果、状態の数値オーバーフローはエラーになります。

現在の実装は2D運動のシミュレーションです。実機・ROS 2・センサー・衝突判定・加減速・リアルタイム制御には未対応です。

## 開発・検証

```bash
cargo fmt -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo build --release --locked --offline
```

GitHub Actionsでも同じチェックと四角形・関数サンプルの実行を設定しています。

- `src/lexer.rs`: トークン化と文字列・数値の解析
- `src/parser.rs`: ASTの構築、構文・変数スコープの検査
- `src/runtime.rs`: 式と文の評価、実行予算、ロボット状態の更新
- `src/main.rs`: ファイル・標準入力を扱うCLI
- `tests/`: 言語仕様とCLIの統合テスト
- `examples/`: 四角形、渦巻き、往復巡回、距離による速度切り替え、関数のサンプル

ライブラリからは `robo_lang::parse` と `robo_lang::simulate` を使用できます。`simulate` は座標、向き、速度、経過時間、出力ログ、ステップ数を返します。

```rust
let program = robo_lang::parse("move(2); turn(90); move(1);").unwrap();
let result = robo_lang::simulate(&program, 1000).unwrap();
assert!((result.robot.x - 2.0).abs() < 1e-9);
assert!((result.robot.y - 1.0).abs() < 1e-9);
```

今後は単位を持つ型、センサー入力、実機用バックエンドの順で拡張できます。
