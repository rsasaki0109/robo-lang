# Robo

ロボットプログラミングのためのプログラミング言語です。Rust製の字句解析器・構文解析器・インタプリタと、実機なしで実行できる2Dシミュレータを備えています。

初めて使う場合は [入門](docs/tutorial.md)、構文と意味の確認には [言語仕様](docs/language.md)、共通のデータ処理には [標準ライブラリ](stdlib/README.md) を参照してください。[初期リリースの到達条件](docs/roadmap.md) も公開しています。現在は0.1.0の開発版です。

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

## ブラウザで遊ぶ

インストール不要のプレイグラウンドを GitHub Pages で公開しています: <https://rsasaki0109.github.io/robo-lang/>

`main` へのpushごとに `.github/workflows/pages.yml` がサイトをビルドして `gh-pages` ブランチへ反映します。リポジトリの Settings → Pages で Source を「Deploy from a branch」、ブランチを `gh-pages` / `(root)` にしてください。

処理系をWebAssemblyにビルドしてブラウザ内で実行し、エディタ・サンプル・障害物の設定・軌跡の再生ビューアを1画面で使えます。「共有」ボタンでコードを含むURLを作れます。ローカルでビルドするには `wasm32-unknown-unknown` ターゲットを追加し、静的サーバーで配信します。

```bash
rustup target add wasm32-unknown-unknown
./scripts/build_site.sh
python3 -m http.server -d target/site 8000
```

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
cargo run --locked --offline -- examples/units.robo
cargo run --locked --offline -- --obstacle 2 -1 2.1 1 examples/sensors.robo
cargo run --locked --offline -- --obstacle 2 -1 2.1 1 --html target/viewer.html examples/visualization.robo
cargo run --locked --offline -- examples/route.robo
cargo run --locked --offline -- examples/strings.robo
cargo run --locked --offline -- examples/tasks.robo
cargo run --locked --offline -- examples/history.robo
cargo run --locked --offline -- examples/generics.robo
cargo run --locked --offline -- examples/match_values.robo
cargo run --locked --offline -- examples/if_values.robo
cargo run --locked --offline -- examples/stdlib.robo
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

`--check` は構文・変数の定義・型・matchの網羅性と、ループ制御の位置を検査します。計算や移動は実行しないため、速度の値、ゼロ除算、添字の範囲、文字列連結の長さ、衝突などの実行時エラーは通常実行で検出します。世界の設定値は `--check` でも検査します。エラーは `入力名:行:列: 内容` に続けて、該当するソース行と `^` を標準エラーに表示し、終了コード1を返します。成功時は終了コード0です。

```text
-:1:6: undefined variable 'missing'
1 | move(missing);
  |      ^
```

import先のエラーはそのファイルの行を表示します。列は1から数えるUnicodeスカラー値の位置です。タブは4個の空白として表示し、制御文字をエスケープします。長い行はエラー位置の周囲120文字までに省略します。ファイルを再度読めない場合は位置とメッセージだけを表示します。

## 言語の使い方

| 機能 | 例 | 意味 |
| --- | --- | --- |
| 単位付き値 | `let distance = 100cm;` | 距離・時間・角度・速度を型として扱う |
| 変数定義 | `let distance = 2;` | 数値変数を定義 |
| 代入 | `distance = distance + 1;` | 定義済みの変数を更新 |
| 計算 | `move((2 + 3) * 0.5);` | `+ - * /`、括弧、単項 `+ -` |
| 条件分岐 | `if distance > 1 { move(1); } else { wait(1); }` | 条件に応じて動作を選択 |
| 条件の値 | `let step = if ready { 50cm } else { 0m };` | 真偽値から同じ型の結果を選択 |
| 比較 | `distance >= 1` | `< <= > >= == !=` で比較 |
| 論理演算 | `enabled && distance < 2` | `&&`、`||`、`!` |
| 繰り返し | `repeat 4 { move(1); }` | 指定回数、ブロックを実行 |
| 条件付き繰り返し | `while position_x() < 2m { move(10cm); }` | 条件が真の間、繰り返す |
| データの巡回 | `for target in route { visit(target); }` | 配列の各要素や文字列の各文字を順に処理 |
| ループ終了 | `break;` | 最も内側のループを終了 |
| 次の反復 | `continue;` | 残りの処理を飛ばして次の反復へ |
| センサー | `let ahead = distance_ahead();` | 前方の障害物までの距離を読む |
| 関数 | `fn square(side: number) { ... }` | 引数を受け取る処理を定義 |
| 戻り値 | `fn double(x: number) -> number { return x * 2; }` | 計算結果を返す |
| 構造体 | `struct Point { x: distance, y: distance }` | 名前と型を持つフィールドをまとめる |
| enum | `enum State { Idle, Moving(distance) }` | 種類ごとに必要なデータを保持 |
| ジェネリクス | `fn identity<T>(value: T) -> T { return value; }` | 型引数で関数・構造体・enumを再利用 |
| パターン分岐 | `match state { State::Idle => {}, State::Moving(d) => { move(d); } }` | 全種類を検査して分岐 |
| 分岐の値 | `let step = match reading { Option::Some(d) => d, Option::None => 0m };` | match式の結果を変数・戻り値・引数に使う |
| モジュール | `import "motion.robo" as motion;` | 別ファイルの関数・型を使う |
| 配列 | `let route: [Point] = [Point(x: 1m, y: 0m)];` | 同じ型の値を順番に保持 |
| 文字列 | `let name: string = "R-01 🤖";` | Unicodeテキストを変数や関数で扱う |
| 文字列連結・変換 | `print(name + ": " + str(position_x()));` | 文字列を連結し、数値・物理量・真偽値を明示的に変換 |
| データの更新 | `route[0].x = 50cm;` | 配列要素・構造体フィールドを更新 |
| 配列への追加 | `push(history, position_x());` | 配列の末尾に同じ型の値を追加 |
| 配列からの取り出し | `let latest = pop(history);` | 末尾を削除してその値を返す |
| 移動 | `move(1);` | 現在の向きへ1メートル。負の値なら後退 |
| 旋回 | `turn(90);` | 反時計回りに90度。負の値なら時計回り |
| 速度 | `speed(0.5);` | 毎秒0.5メートル。正の値が必要 |
| 待機 | `wait(1);` | シミュレーション時間を1秒進める |
| 表示 | `print(distance);` | 値を表示 |
| 文字列表示 | `print("完了");` | 文字列を表示 |
| コメント | `// 前進する` | 行末までをコメントにする |

文の末尾には `;` が必要です。`repeat`、`while`、`for`、`if`、match文、`fn`、`struct`、`enum` の閉じ括弧の後には付けません。

変数には単位なし数値、真偽値（`true`、`false`）、文字列、距離、時間、角度、速度、構造体、enum、配列を保持できます。型は定義時に決まり、違う型の値は代入できません。繰り返しの中で定義した変数はそのブロックだけで使え、毎回作り直されます。外側の変数への代入は次の繰り返しにも引き継がれます。同じスコープでの変数の二重定義は禁止です。繰り返し回数は開始時に一度だけ評価します。

```text
let distance = 0.5;
repeat 3 {
    move(distance);
    distance = distance + 0.5;
}
print(distance); // 2
```

数値は有限な倍精度浮動小数点数です。`1`、`0.25`、`1e-3` の表記に対応します。変数名は英字または `_` から始め、続きには数字も使えます。`let`、`repeat`、`while`、`for`、`in`、`break`、`continue`、`if`、`else`、`true`、`false`、`fn`、`return`、`struct`、`import`、`as`、`enum`、`match` は予約語です。

## 文字列

`string` はUnicodeテキストの型です。変数の型注釈、関数の引数・戻り値、構造体フィールド、enumのデータ、配列の要素として使えます。空文字列 `""` にも型があるため、型注釈なしで定義できます。

```text
fn status(name: string, position: distance) -> string {
    return name + ": " + str(position);
}

let robot: string = "R-01 🤖";
move(50cm);
print(status(robot, position_x())); // R-01 🤖: 0.5m
print(len(robot)); // 6
print(robot[5]); // 🤖
let names: [string] = [robot, "R-02"];
names[1] = "R-03";
```

- `+` は文字列同士を連結します。数値・物理量・真偽値は `str(value)` で明示的に変換してください。`str(100cm)` は `"1m"`、`str(true)` は `"true"` を返し、文字列を渡すとその文字列を返します。構造体・enum・配列の変換には対応せず、表示するときは直接 `print(value)` を使います。
- `== != < <= > >=` は文字列同士で使えます。等価比較は内容の完全一致、大小比較はUnicodeのコードポイント順の辞書順です。文字の正規化や言語ごとの並べ替えは行いません。
- `len(text)` と添字はUnicodeスカラー値を数えます。`len("🤖日本")` は3、`"🤖日本"[1]` は `"日"` です。結合文字を使った `"é"` や国旗 `"🇯🇵"` はそれぞれ2で、画面で見える文字の数とは異なる場合があります。
- 添字は0から始まる単位なし数値の整数です。空文字列や負数・小数・範囲外へのアクセスは実行時エラーです。`text[0] = "a";` のような1文字の書き換えには対応しません。文字列全体の再代入や、文字列を保持するフィールド・配列要素の更新はできます。コピーを更新しても元の値は変わりません。
- 文字列リテラルは二重引用符で囲み、`\n`、`\t`、`\r`、`\0`、`\"`、`\\` を使えます。ソースに改行を直接書く場合はエラーです。`print(text)` は内容をそのまま出力し、配列・構造体・enum内の文字列は引用符とエスケープを付けて表示します。

ひとつの文字列はUTF-8で65,536バイトまでです。リテラルはエスケープを解釈した後のサイズを解析時に検査し、連結結果は実行時に検査します。部分文字列、補間、数値への変換には未対応です。

作業名を持つ構造体とイベントのenumからログを組み立てる例は `examples/strings.robo` にあります。3秒で1.5メートル進み、日本語の作業名と座標を出力します。

```bash
cargo run -- --check examples/strings.robo
cargo run -- --html target/strings.html examples/strings.robo
```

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

条件には真偽値が必要です。数値を暗黙に真偽値に変換しません。移動・速度・待機・旋回は対応する物理量、または互換性のため単位なし数値を受け取ります。繰り返し回数は単位なし数値が必要です。`print` は数値・物理量・真偽値・文字列・構造体・enum・配列を表示できます。

`else` は省略でき、`else if` で複数の条件を指定できます。選ばれた分岐だけを実行します。各分岐の変数はそのブロックの中でのみ使え、外側の変数を更新する代入はブロックの終了後も残ります。実行しない分岐も構文・変数・型の検査を受けます。

演算の優先順位は、高い順にフィールド・添字アクセス、単項 `+ - !`、`* /`、`+ -`、`< <= > >=`、`== !=`、`&&`、`||` です。`&&` と `||` は短絡評価を行い、左辺で結果が決まった場合は右辺を実行しません。`1 < x < 3` のような比較の連結には対応せず、`1 < x && x < 3` と書きます。大小比較は同じ型の数値・物理量・文字列同士、等価比較は同じ型同士で行います。数値の等価比較は浮動小数点数の厳密な比較です。

## 値を返すif式

条件から値を選び、変数・引数・戻り値・計算に使えます。

```text
fn choose<T>(condition: bool, a: T, b: T) -> T {
    return if condition { a } else { b };
}

let step = if true { 50cm } else { 0m };
let status = if step == 0m { "idle" } else if step < 1m { "advancing" } else { "arrived" };
move(step);
print(status);
```

条件は真偽値で、両枝の結果は同じ型である必要があります。各 `{ ... }` には式を1つ書き、式の後に `;` は付けません。最後の `else { 式 }` は必須です。`let`・`return` の文末には通常通り `;` を付けます。文のブロックを持つ既存のif文では `else` を省略できます。複数の文を実行して値を返す場合は関数を使ってください。

型注釈や関数の引数・戻り値から、枝の空配列やジェネリック型を推論します。受け取る型がない場合も、もう一方の枝に型が分かる値があれば補えます。`if ready { [] } else { [1] }` の型は `[number]` です。両枝が `[]` の場合は注釈が必要です。選ばれない枝も型検査します。

実行時は条件を一度評価してから選ばれた枝だけを評価します。`if true { 1 } else { 1 / 0 }` は `1` を返し、ゼロ除算は起きません。配列の変更やセンサーの呼び出しも選ばれた枝だけです。`else if` は内側のif式として扱い、後ろの演算やフィールド・添字アクセスはif式全体に適用します。

`examples/if_values.robo` はジェネリックな選択、状態表示、配列の選択を使います。最終位置は0.75メートル、経過時間は1.25秒です。

## forループ

`for 名前 in 式 { 文... }` は配列の各要素を順に処理します。要素型からループ変数の型を推論するので、構造体・enum・物理量もその型のまま扱えます。

```text
let distances: [distance] = [25cm, 50cm, 1m];
for step in distances {
    move(step);
}

for character in "🤖日本" {
    print(character); // 🤖、日、本の順に出力
}
```

- 対象の式は、ループ変数を作る前に一度だけ評価します。配列・文字列を返す関数も対象にできます。文字列はUnicodeスカラー値ごとに、1文字の `string` を渡します。
- 開始時の値を保持して巡回します。本体で元の配列の要素を書き換えたり、配列・文字列全体を再代入したりしても、巡回する内容は変わりません。ループ変数は値のコピーで、フィールド・配列要素を更新しても元のデータには影響しません。
- ループ変数と本体で定義する変数は、各反復で新しく作ります。その反復の本体だけで使え、外側の同名変数を隠せます。同じ本体でループ変数を `let` でもう一度定義することはできません。外側の変数への代入は引き継がれます。
- `continue;` は次の要素へ、`break;` は最も内側のループの外へ進みます。`return` は関数全体を終了します。`match` 内からもこれらを使えます。
- 空の配列・文字列は本体を実行しません。本体の型は検査します。空配列は `let values: [distance] = [];` のように要素型を決めてから使ってください。`for value in [] {}` は型を推論できずエラーです。
- 対象が定数で要素を持つ場合でも、戻り値のある関数にはループ後などの戻り経路が必要です。ループ変数の型注釈・分解パターン・範囲式には未対応です。

配列による経路は `examples/route.robo`、モジュールを使う例は `examples/modules/main.robo`、名前付き作業のログは `examples/strings.robo` で試せます。`examples/tasks.robo` はenumの作業一覧を処理し、0秒の待機を飛ばし、完了で停止します。障害物がなければ3.5秒で1.5メートル、以下の障害物がある場合は1.5秒で0.5メートル進んで停止します。

```bash
cargo run -- --check examples/tasks.robo
cargo run -- --html target/tasks.html examples/tasks.robo
cargo run -- --obstacle 1 -1 1.1 1 examples/tasks.robo
```

## 条件付きループとループ制御

```text
let count = 0;
while count < 5 {
    count = count + 1;
    if count == 2 {
        continue;
    }
    if count == 4 {
        break;
    }
    print(count); // 1, 3
}
```

`while` の条件は真偽値です。各反復の前に評価し直し、偽になったら終了します。条件内の関数やセンサーも毎回呼び出します。ブロック内の変数は反復ごとに作り直され、外側への代入は引き継がれます。

`break;` は最も内側の `repeat`、`while`、`for` を終了します。`continue;` はその反復の残りを飛ばします。`while` では条件を再評価し、`repeat` では次の回、`for` では次の要素へ進みます。ループの外では使えず、関数から呼び出し元のループを操作することもできません。実行しない分岐や関数も検査します。`return` はループを含む関数全体を終了します。

無限ループや空のループも実行予算を消費し、上限でエラーになります。`while true` 内で値を返す場合も、戻り値を持つ関数ではループ後の `return` が必要です。型検査はループが必ず実行されるとは判断しません。

## 仮想センサーと障害物

センサーは引数なしの組み込み関数です。現在のシミュレータ状態を返し、式・条件・ユーザー定義関数から使えます。

| 関数 | 戻り値の型 | 内容 |
| --- | --- | --- |
| `distance_ahead()` | `distance` | 正面の最も近い障害物までの距離。検出がなければ最大検出距離 |
| `position_x()` | `distance` | X座標 |
| `position_y()` | `distance` | Y座標 |
| `heading()` | `angle` | 反時計回りの向き、0度以上360度未満 |
| `elapsed()` | `duration` | シミュレーション上の経過時間 |

計測値も型検査を受けます。`distance_ahead() > 30cm` は有効ですが、単位なしの `distance_ahead() > 0.3` は型エラーです。

障害物はCLIの `--obstacle MIN_X MIN_Y MAX_X MAX_Y` で配置します。座標は単位なしの数値をメートルとして解釈し、負の座標にも対応します。軸に沿った長方形で、最小座標は最大座標より小さくする必要があります。オプションを繰り返すと複数配置できます。`--sensor-range METRES` は有限な正の最大検出距離を指定します。初期設定は障害物なし、検出距離10メートルです。

```bash
./target/release/robo --obstacle 2 -1 2.1 1 examples/sensors.robo
```

この例は前方2メートルに壁を置き、センサーを使って30センチ手前の `x=1.700` で停止します。制御の中心は以下です。実行可能なサンプルでは関数にまとめています。

```text
speed(50cm/s);
while distance_ahead() > 30cm {
    let remaining = distance_ahead() - 30cm;
    if remaining < 10cm {
        move(remaining);
        break;
    }
    move(10cm);
    wait(100ms);
}
```

前方距離は現在の向きへの一本の直線で測ります。理想的な計測で、ノイズや測定遅延はありません。検出範囲外では最大検出距離を返すため、その距離にある障害物と未検出を区別しません。この接近サンプルは障害物の配置を前提とし、壁がなければ実行予算の上限で停止します。

ロボットは大きさのない点として扱います。`move` は移動経路全体を検査し、後退や長い移動でも障害物を通り抜けません。境界への接触も衝突です。衝突した移動はエラーになり、障害物の手前で自動停止はしません。開始位置が障害物の内部や境界なら、実行開始時にエラーになります。

## 実行履歴の可視化

`--html FILE` を付けると、シミュレーションの結果をブラウザで開けるHTMLファイルに保存します。JavaScriptを有効にしたブラウザが必要です。HTMLだけで動き、外部ライブラリ・サーバー・ネットワーク接続は不要です。

```bash
cargo run --locked --offline -- --obstacle 2 -1 2.1 1 --html target/viewer.html examples/visualization.robo
```

生成された `target/viewer.html` をブラウザで開いてください。このサンプルはセンサーで壁の50cm手前まで近づき、あらかじめ決めた経路で上側を迂回します。障害物を自由に避ける経路探索ではなく、接近制御と可視化を試す例です。

- 軌跡、障害物、ロボットの位置と向き、前方センサーを表示します。
- 再生・一時停止・先頭・前後の操作への移動・スライダーで履歴をたどれます。再生速度は1倍・2倍・4倍です。
- 選択した操作の位置・向き・速度・経過時間・前方距離と、ソースの行・列を表示します。
- 軌跡とセンサーの表示を切り替えられます。画面外のセンサー線は切り取り、距離の値は表示します。
- スマートフォンの画面幅にも対応します。プログラムの出力は全体のログとして表示します。

開いた直後は最終状態を表示します。最終状態で再生を押すと先頭から始め、途中から再生した場合は選択位置から続けます。履歴は初期状態と、成功した `move`・`turn`・`speed`・`wait` の後の状態です。各操作を一定間隔で切り替える再生で、移動の途中を補間したり実時間に合わせて再現したりはしません。センサー値は選択した状態と同じ世界から計算します。履歴の記録は実行予算を消費しません。

出力先の親ディレクトリは事前に用意してください。既存ファイルは上書きせず、別の出力名を指定すると保存できます。構文エラー・衝突・実行予算超過などで実行が失敗した場合はHTMLを生成しません。`--check` との併用はできません。標準入力のプログラムにも使えます。

## enumとmatch

ロボットの状態や計測結果を、取りうる種類と、その種類に必要なデータで表せます。

```text
enum State { Idle, Moving(distance), Stopped }

let state = State::Moving(75cm);
match state {
    State::Idle => { print("idle"); },
    State::Moving(remaining) => { move(remaining); },
    State::Stopped => { print("stopped"); },
}
```

`enum 名前 { バリアント, バリアント(型, ...), ... }` は最上位に定義します。`State::Idle` のようなデータを持たない値と、`State::Moving(1m)` のようなデータを持つ値を作れます。データを持たない値は `State::Idle()` とも書けます。データは位置引数で指定し、書いた順に一度ずつ評価します。

バリアントのデータには組み込み型・構造体・enum・配列を使えます。関数の引数・戻り値、変数の型注釈、構造体フィールド、配列の要素にもenum型を指定できます。`enum Samples { Data([distance]) }` に対する `Samples::Data([])` は、空配列の型を引数の型から判断します。後に定義する型も参照できます。

`match 値 { パターン => { 文... }, ... }` は値を一度評価して、選ばれた分岐だけを実行します。対象はenumの値です。`State::Moving(remaining)` のようにデータを変数へ取り出し、不要な要素は `_` で捨てられます。バリアントのデータを直接フィールドや添字で読むことはできません。

- すべてのバリアントを扱う必要があります。書き忘れると `--check` でも不足した名前を表示します。既知の定数に対するmatchも全種類を検査します。
- 最後に `_ => { ... }` を置いて、まだ扱っていないバリアントをまとめて扱えます。同じバリアントを複数書くことや、すでに全種類を扱った後の分岐はエラーです。
- パターンの変数と分岐内のローカル変数は、その分岐の中でだけ使えます。外側の変数を隠せます。取り出した配列・構造体を更新しても、元のenumの値は変わりません。
- `break`・`continue` はmatchを囲む最も内側のループを対象にします。`return` は関数を終了します。網羅したすべての分岐が値を返すmatchは、関数の戻り値の検査を満たします。
- 選ばれない分岐や使わない関数も型検査します。引数や取り出したデータの物理量の型を保持します。
- enum同士の等価比較は、同じ型のバリアントとデータを比較します。名前の異なるenumは、バリアントが同じでも別の型です。表示は `State::Moving(0.75m)` の形です。

モジュールのenumも `control::State` 型、`control::State::Moving(1m)` の値、`control::State::Moving(d)` のパターンとして使えます。同じファイルを別名で読み込んでも同じ型です。

分岐条件のガード、入れ子のパターン、数値や真偽値のパターンには未対応です。再帰的なenum型も、配列・構造体を経由する場合を含め拒否します。enumには1〜64個のバリアントを定義でき、各バリアントのデータは64個までです。

状態を遷移させて最大2メートル進む例は `examples/states.robo` にあります。障害物がある場合は50センチ手前で停止します。

```bash
cargo run -- --check examples/states.robo
cargo run -- examples/states.robo
cargo run -- --obstacle 2 -1 2.1 1 --html target/states.html examples/states.robo
```

障害物がない場合は4秒で2メートル、上の配置では3秒で1.5メートル進みます。最後の状態はどちらも `State::Stopped` です。

## 値を返すmatch式

`match 値 { パターン => 式, ... }` は選ばれた分岐の値を返します。変数の初期値、代入、関数の引数・戻り値、計算や条件の一部として使えます。

```text
enum Option<T> { Some(T), None }

fn unwrap_or<T>(reading: Option<T>, fallback: T) -> T {
    return match reading {
        Option::Some(value) => value,
        Option::None => fallback,
    };
}

let reading = Option::Some(50cm);
let step = match reading {
    Option::Some(value) => value,
    Option::None => 0m,
};
move(step);
print(unwrap_or(Option::None, "no reading"));
```

- 対象はenumです。match文と同じく、対象を一度評価し、全バリアントの網羅性・重複・到達しない分岐・取り出すデータの型を検査します。最後の `_ => 式` で残りのバリアントを扱えます。
- 各分岐は値を返す式を1つ書き、分岐の間には `,` が必要です。最後の `,` は省略できます。`let ... = match ...;` や `return match ...;` の文末には `;` を付けます。複数の文や `break`・`continue`・`return` を分岐で実行するときは、ブロックを持つmatch文や関数を使います。値を返すブロック式は未対応です。
- すべての分岐は同じ型を返す必要があります。物理量も厳密に検査し、距離と時間を混ぜるとエラーです。選ばれない分岐や使わない関数も検査します。値を返さない関数呼び出しは分岐の結果に使えません。
- 結果を受け取る型から、各分岐の空配列やジェネリック型を推論できます。`let values: [number] = match state { ... => [], ... => [] };` が使えます。受け取る型がない場合は、型の分かる別の分岐から補います。例えば `... => Option::None, ... => Option::Some(1)` は両方を `Option<number>` とします。型を決められない場合は型注釈や型引数の明示が必要です。対象のenum型は対象の式から決め、分岐や結果の型からは逆算しません。
- パターンの変数はその分岐の式の中でだけ使え、外側の同名変数を隠せます。`_` でデータを捨てられます。返す配列・構造体・enumも値として扱い、結果を更新しても元の値は変わりません。
- 実行するのは選ばれた式だけです。ほかの分岐のセンサー・関数・配列の変更・実行時エラーは発生しません。`&&`・`||` の短絡評価でmatch式全体を飛ばす場合は、対象の式も評価しません。match式の入れ子も使え、既存の式の深さ・呼び出し・実行予算の上限を適用します。

`Option<T>`・`Result<T, E>` の値を処理し、match式で移動量・待機時間・終了条件を選ぶ例は `examples/match_values.robo` にあります。0.75メートル進み、経過時間は1.25秒です。

```bash
cargo run -- --check examples/match_values.robo
cargo run -- --html target/match-values.html examples/match_values.robo
```

## ジェネリクス

関数・構造体・enumに型パラメータを定義し、同じ定義を異なる型で使えます。`Option<T>` は値がある場合とない場合を表す、ユーザー定義のenumです。特別な組み込み型ではありません。

```text
enum Option<T> { Some(T), None }
struct Box<T> { value: T }

fn identity<T>(value: T) -> T {
    return value;
}

fn last<T>(values: [T]) -> Option<T> {
    let result: Option<T> = Option::None;
    for value in values {
        result = Option::Some(value);
    }
    return result;
}

print(identity(42));
print(identity("R-01 🤖"));
print(Box(value: 50cm));
let reading: Option<distance> = last([25cm, 50cm]);
match reading {
    Option::Some(value) => { move(value); },
    Option::None => { print("no reading"); },
}
let missing: Option<string> = last([]);
print(missing); // Option<string>::None
```

- 定義は `<T>`、複数なら `<T, U>`、型注釈は `Option<distance>` の形式です。関数の引数、構造体のフィールド、enumのデータから型引数を推論します。`identity(42)` は `identity::<number>(42)`、`Option::Some(50cm)` は `Option::<distance>::Some(50cm)` と同じ型・動作になります。
- 変数の型注釈、代入先、関数の引数・戻り値など、受け取る型が分かっている場合はそこからも推論します。`let reading: Option<distance> = Option::None;` や `let values: [number] = identity([]);` が使えます。入れ子の呼び出し・フィールドの生成・配列要素にも型を渡します。
- 同じ呼び出しの後ろの引数や別のフィールドから、空の配列・データのないバリアントの型を補えます。例えば `append([], "ready")` は `fn append<T>(values: [T], value: T) -> [T]` の `T` を `string` と推論します。`[Option::None, Option::Some(1)]` も同じ要素型を推論します。等価比較は相手の型、論理演算は真偽値型を文脈として使います。値の実行順は記述した順のままです。
- 型をひとつに決められない `print(Option::None);` や `identity([]);` はエラーです。受け取る値に型注釈を付けるか、`Option::<distance>::None` や `identity::<[number]>([])` のように型引数を明示してください。明示した型引数は優先し、省略した場合だけ推論します。複数の型引数の一部だけの指定、`_` による穴、既定値は未対応です。`Option::Some::<distance>(50cm)` の書き方も使えます。
- 推論は式とその受け取り先の範囲で行います。後続の文、matchのパターン、フィールド参照・添字・算術式の結果からは型を逆算しません。必要な場合は途中の値に型注釈を付けるか型引数を明示します。例えば `let value = Option::None;` の型を、後の `value = Option::Some(1);` から決めることはできません。
- `match` のパターンは `Option::Some(value)` のままです。対象の `Option<distance>` からデータの型を決め、すべての分岐の型と網羅性を検査します。
- 数値・真偽値・文字列・物理量・構造体・enum・配列を型引数として渡せます。`Option<Option<number>>` や `[Box<string>]` も使えます。`Result<T, E>` のように複数の型パラメータを持つenumも定義できます。
- 型引数は型の同一性に含まれます。`Option<number>` と `Option<string>` は異なる型で、代入・比較・配列要素・関数の引数でも取り違えるとエラーになります。フィールドやデータを持たない型にもこの規則を適用します。表示には `Box<distance>(value: 0.5m)` のように具体的な型を含めます。
- 関数の本体は未使用でも定義時に検査します。`T` の値はコピー・代入・戻り値・表示・同じ型との等価比較に使え、`[T]` は通常の配列操作に使えます。`T` だけでは数値・文字列・真偽値などの性質は保証されないため、`value + value`、`move(value)`、`str(value)` などには使えません。トレイトや型パラメータの制約は未対応です。
- 型パラメータは定義の中だけで有効です。関数の呼び出し元の型引数も、呼び出した関数へ推論または明示で引き継げます。モジュールでは `library::identity("ready")`、型注釈付きの `library::Option::None`、`library::Box<number>` のように使います。同じファイルへのimportの別名でも型の同一性は保たれます。
- 型パラメータ・型引数は各16個までです。型引数も含めて型の深さは32層、展開するひとつの型の構成要素は4,096個、具体的なジェネリック構造体・enumの異なる組み合わせは型検査・実行それぞれで512種類までです。関数は型ごとに本体を複製せず実行します。型引数を変える再帰呼び出しも実行時にこの上限を検査します。型検査では、文脈を補って再検査する分も含め、プログラム全体で1,000,000回まで式を検査します。定義間の再帰的な型参照は、型引数を経由するものも含め未対応です。

数値・文字列・距離に同じ関数を使い、空の配列を `Option::None` として扱う例は `examples/generics.robo` にあります。

```bash
cargo run -- --check examples/generics.robo
cargo run -- --html target/generics.html examples/generics.robo
```

## モジュール

ファイルごとに構造体・enum・関数を分け、名前空間を通して使えます。

```text
// geometry.robo
struct Point { x: distance, y: distance }

fn origin() -> Point {
    return Point(x: 0m, y: 0m);
}
```

```text
// main.robo
import "geometry.robo" as geometry;

let target: geometry::Point = geometry::origin();
target.x = 1m;
move(target.x);
```

`import "パス" as 名前;` は最上位に書きます。パスは**読み込む側のファイルがあるディレクトリ**から解決します。モジュールも別のファイルを読み込めます。定義・importの記述順は問いません。`名前::関数(...)`、`名前::構造体(...)`、型注釈の `名前::構造体` や `[名前::構造体]` が使えます。enumは `名前::enum型::バリアント` で使えます。

読み込んだファイルの最上位の関数・構造体・enumはすべて公開されます。そのファイル内で読み込んだ別モジュールの名前空間は公開されません。必要なファイルを呼び出す側でも直接importしてください。モジュール内の関数は同じファイルの関数・構造体・enum型を修飾なしで参照し、変数は引数と自身のローカルスコープから参照します。

- 読み込むファイルには関数・構造体・enum・importだけを置きます。最上位の実行文は入口のファイルに置きます。読み込み自体はロボットを動かさず、実行ステップを消費しません。
- importの別名は、同じファイル内の別名・関数・構造体・enum・組み込み名と重複できません。ローカル変数とは別の名前空間です。
- 同じファイルを複数の別名・相対パス・シンボリックリンクで読み込んでも、その構造体・enumは同じ型です。別ファイルに定義した同名構造体・enumは別の型です。型エラーや値の表示では、最初に読み込んだ名前空間を型名に使います。
- ファイルがない場合、公開されていない名前、循環importはエラーです。使わないモジュール関数も型検査します。
- 診断にはファイル名・行・列を表示します。HTML再生でも、各操作が入口とモジュールのどちらで実行されたかを表示します。ファイル名は絶対パスに正規化します。
- 入口を含め64ファイル、同時の読み込みは入口を含め32段までです。ソース全体で100,000トークン・16 MiBまでです。制限は一度読み込んだファイルごとに数えます。

座標データ・移動処理・センサー計測を4ファイルに分けた例があります。

```bash
cargo run -- --check examples/modules/main.robo
cargo run -- --html target/modules.html examples/modules/main.robo
```

標準入力と `parse(source)` は単独のソース用で、importには対応しません。ファイルを使うライブラリ利用では `parse_file(path)` を使います。メモリ上の複数ソースは `parse_with_loader(ModuleSource { name, text }, loader)` で読み込めます。loaderは読み込む側の名前とimportパスを受け取り、ソースまたはエラーメッセージを返します。同じモジュールには必ず同じ `name` を返してください。このAPIはファイルを自動で読みません。

## 標準ライブラリ

`stdlib/` にRobo自身で書いた共通処理を用意しています。通常の相対importで使い、ネットワークや初期化サービスは必要ありません。

```text
import "../stdlib/option.robo" as option;
import "../stdlib/array.robo" as array;

let history: [distance] = [];
let latest: option::Option<distance> = array::last(history);
move(option::unwrap_or(latest, 0m));
```

このパスは `examples/` にプログラムを置く場合の例です。自分のプログラムの位置に合わせて変更してください。`Option<T>` は値の有無、`Result<T, E>` は成功または型付きエラーを表します。空の配列を `first`・`last` で参照すると `None` を返し、配列の内容は変えません。`Result::Err` は通常のデータで、実行時エラーを自動で捕捉する機能はありません。

APIと型推論の注意点は [標準ライブラリの説明](stdlib/README.md)、実行例は `examples/stdlib.robo` にあります。

## 構造体と配列

座標・センサー値などを構造体にまとめ、経路や計測履歴を配列で扱えます。

```text
struct Point { x: distance, y: distance }

fn offset(point: Point, dx: distance) -> Point {
    point.x = point.x + dx;
    return point;
}

let route: [Point] = [
    Point(x: 1m, y: 0m),
    Point(x: 1m, y: 1m),
];
route[0] = offset(route[0], 25cm);
route[1].y = 150cm;
print(route[0].x); // 1.25m
print(len(route)); // 2
```

構造体は最上位で `struct 名前 { フィールド: 型, ... }` と定義します。型には組み込み型・他の構造体・enum・配列を使えます。後に定義する型も参照できます。フィールドのない構造体は `struct Empty {}` と定義し、`Empty()` で作れます。

値は `Point(x: 1m, y: 2m)` のように**名前付きフィールド**で作ります。すべてのフィールドを一度ずつ指定してください。フィールドの指定順は自由で、値の式は書いた順に一度ずつ評価します。`point.x` で読み、`point.x = 50cm;` で更新します。未知・重複・不足したフィールドや、単位を含む型の取り違えは `--check` でもエラーになります。フィールドが同じでも、名前の違う構造体は別の型です。構造体の表示ではフィールドを名前順に並べます。

配列は `[1, 2, 3]` と書き、全要素を同じ型にします。`[25cm, 1m]` は距離の配列ですが、`[1m, 1s]` は型エラーです。配列の型は `[number]`、`[Point]`、`[[distance]]` のように表します。長さは型に含まれず、同じ要素型なら長さの違う配列を代入できます。

```text
let values: [number] = [];
values = [1, 2, 3];
values[1] = 4;
print(values); // [1, 4, 3]
```

`let 名前: 型 = 値;` で型を明示できます。空配列は要素型を推論できないため、型注釈や、関数の引数・戻り値・構造体フィールド・代入先などの型が必要です。`len([])` は特別に0を返します。`len(array)` は要素数を単位なし数値として返します。

添字は0から始まる単位なし数値の整数です。負数・小数・範囲外のアクセスは実行時エラーになります。空配列には添字アクセスできません。入れ子も `route[0].x` や `matrix[1][0]` と読んだり更新したりできます。代入対象は変数から始め、添字を左から右へ一度ずつ評価・検査してから右辺を評価します。

構造体・配列も**値渡し**です。代入や関数への受け渡しで作ったコピーを更新しても、元の値や同じデータから作った別の要素は変更されません。等価比較は同じ型同士で行い、配列は長さと内容、構造体は各フィールドを比較します。

実行可能な例は `examples/route.robo` にあります。経路を `[Point]`、センサー状態を `Readings` で表し、関数とループで巡回して8秒で原点に戻ります。各目的地へはX軸、Y軸の順に移動するモデルです。障害物を置くと従来通り移動経路の衝突を検出します。

```bash
cargo run --locked --offline -- examples/route.robo
cargo run --locked --offline -- --html target/route.html examples/route.robo
```

構造体・配列のリテラルでは末尾のカンマを使えます。再帰的な構造体型、可変長引数には現在未対応です。

## 配列への追加と取り出し

`push(array, value)` は末尾へ値を追加し、`pop(array)` は末尾を削除してその値を返します。配列の要素型は変わりません。計測履歴を蓄積したり、後で実行する作業や帰還するための移動量を保存したりできます。

```text
let history: [distance] = [];
push(history, position_x());
move(50cm);
push(history, position_x());
let saved = history;
let latest: distance = pop(history);
print(latest); // 0.5m
print(history); // [0m]
print(saved); // [0m, 0.5m]
```

- 最初の引数には書き換え可能な配列を指定します。変数だけでなく `push(robot.history, sample)`、`pop(rows[0])` のようなフィールド・配列要素にも使えます。`push([1], 2)` や `pop(make_array())` のような一時的な値は使えません。文字列への追加・取り出しにも対応しません。
- `push` の値は配列の要素型と同じ型が必要です。`push` は戻り値を持たず、`pop` はその要素型の値を返します。構造体・enum・文字列・配列も追加・取り出しができ、`[[distance]]` へ追加する `[]` の型は対象から判断します。
- 指定した変数・フィールド・要素を更新します。別の変数へコピーした配列は変わりません。ユーザー定義関数へ渡した配列もコピーなので、その関数内での追加・取り出しは呼び出し元に影響しません。変更した配列を共有するときは戻り値として返してください。`for` は追加・削除前の開始時の値を巡回します。
- 添字は左から右へ一度ずつ評価・検査し、その後で追加する値を評価します。`push(values, pop(values))` は最後の値を取り出してから同じ末尾へ追加します。引数の評価で同じ変数が変わった場合、評価後の値に操作を適用し、確定した添字の範囲をもう一度検査します。添字の式を再実行することはありません。
- 通常の代入でも右辺での取り出しを保持します。`let values = [1, 2, 3]; values[0] = pop(values);` の結果は `[3, 2]` です。対象の要素が取り出しで存在しなくなった場合は実行時エラーになります。
- 空の配列からの `pop` は実行時エラーです。`--check` は型・引数・書き換え先を検査します。配列の10,000要素、入れ子全体の100,000セルの上限は追加後も適用されます。取り出すとその値の分だけセル数が減ります。任意の位置への挿入・削除には未対応です。

計測履歴と移動量を実行中に蓄積し、最後に移動量を取り出して元の位置へ帰還する例は `examples/history.robo` にあります。通常は4秒で往復し、5件の履歴を保存します。以下の障害物を置くと2秒で往復し、3件の履歴を保存します。前方の余裕を確認してから移動する例で、動的な障害物や経路探索には対応しません。

```bash
cargo run -- --check examples/history.robo
cargo run -- --html target/history.html examples/history.robo
cargo run -- --obstacle 1 -1 1.1 1 examples/history.robo
```

## ユーザー定義関数

処理を名前と引数でまとめて再利用できます。引数には `number`、`bool`、`string`、`distance`、`duration`、`angle`、`speed`、構造体名、enum名、配列の `[T]` 型を指定します。返す値がある場合は `->` の後に同じ型名のいずれかを指定します。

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
- 組み込みコマンド・センサー・`len`・`str`・`push`・`pop`・構造体・enumと同じ名前では関数を定義できません。関数は数値・真偽値・文字列・物理量・構造体・enum・配列を受け取り、返します。

## 単位付きの型

単位の取り違えを実行前に検出できます。

```text
move(1m);
wait(500ms);
turn(90deg);
speed(50cm/s);
```

| 型名 | リテラルの単位 | 内部計算と表示の基準単位 |
| --- | --- | --- |
| `distance` | `m`、`cm` | メートル (`m`) |
| `duration` | `s`、`ms` | 秒 (`s`) |
| `angle` | `deg` | 度 (`deg`) |
| `speed` | `m/s`、`cm/s` | メートル毎秒 (`m/s`) |

`100cm` と `1m` は同じ型・値です。単位は数値に続けて書きます。`1 m` のように空白で区切りません。指数表記にも対応し、`1e2cm` は `1m` です。`print(250ms)` は基準単位に換算して `0.25s` を表示します。ロボットの操作ログと最終状態も、従来と同じ基準単位です。

変数の型は値から推論されます。関数の引数と戻り値にも物理量の型を指定できます。

```text
fn travel_time(length: distance, pace: speed) -> duration {
    return length / pace;
}

let distance = 100cm;
let pace = 50cm/s;
speed(pace);
move(distance);
wait(travel_time(distance, pace));
```

加減算・比較は同じ型同士で行います。単位の尺度が違っても、同じ型なら自動換算します。`1m + 50cm` は `1.5m`、`1s == 1000ms` は `true` です。`1m + 1s` や `move(1s)` は型エラーになります。

乗除算は、現在次の計算に対応しています。

| 計算 | 結果 | 例 |
| --- | --- | --- |
| 物理量 × 単位なし数値、単位なし数値 × 物理量 | 元の物理量 | `50cm * 2` → `1m` |
| 物理量 ÷ 単位なし数値 | 元の物理量 | `1s / 2` → `0.5s` |
| 同じ型の物理量 ÷ 物理量 | 単位なし数値 | `1m / 50cm` → `2` |
| 距離 ÷ 時間 | 速度 | `1m / 2s` → `0.5m/s` |
| 距離 ÷ 速度 | 時間 | `1m / 0.5m/s` → `2s` |
| 速度 × 時間、時間 × 速度 | 距離 | `0.5m/s * 2s` → `1m` |

面積・加速度・角速度など、他の派生型を作る計算はまだ対応せず、型検査で拒否します。ゼロ除算や非有限な計算結果は従来通り実行時エラーです。物理量も倍精度浮動小数点数で計算し、等価比較は厳密な比較です。

既存プログラムとの互換性のため、組み込みの `move`、`turn`、`wait`、`speed` は単位なし数値も受け取ります。それぞれメートル・度・秒・メートル毎秒として解釈します。**物理量と単位なし数値の暗黙の型変換は、計算・代入・ユーザー定義関数では行いません。** 単位検査を利用するプログラムでは物理量リテラルと型付き引数を使ってください。

`1m/s` はひとつの速度リテラルです。変数 `s` で距離を割る場合は `1m / s` と空白を入れます。`1m/seconds` のような他の変数名は通常の除算として扱います。

実行可能な例は `examples/units.robo` にあります。単位付き引数で四角形を走り、500ミリ秒待機して、8.5秒で原点に戻ります。

## シミュレータのモデル

初期位置は `(0, 0)` メートル、向きはX軸の正方向（0度）、速度は毎秒1メートルです。Y軸の正方向は90度です。移動時間は距離の絶対値を速度で割った値です。旋回は瞬時に完了するモデルで、待機は実際にスリープせずシミュレーション時間を進めます。

最終状態と操作ログは小数点以下3桁で表示します。内部計算は丸めずに行います。`steps` は実行した文、`repeat` の各反復、`while` の各条件評価、関数・センサーの各呼び出しの合計です。`while` の終了時の偽の条件評価も数えます。呼び出し文は文と呼び出しで2ステップを消費し、式の中の呼び出しも実行予算を消費します。関数・構造体・enumの定義そのものはステップを消費しません。配列・構造体・enumの生成には生成1回と各要素・フィールド・データ、データの表示・等価比較には値を構成するセル数に応じたステップを追加で数えます。フィールド・要素の代入では各アクセスと、更新する経路の各コンテナの要素数を数えます。空の繰り返しも実行予算を消費します。

ジェネリック関数の呼び出しや構造体・enumの生成では、明示・推論した型引数を具体化し、型の各構成要素も1ステップとして数えます。例えば `identity::<[[number]]>([])` の型引数は配列2層と数値型の3ステップです。明示と推論の同じ型引数は同じ実行コストです。ジェネリックではない呼び出しには追加しません。

match文は文の1ステップ、match式は式の1ステップに加え、選ばれた分岐までに検査した各パターンを1ステップ、データを取り出す各位置を1ステップとして数えます。`_` で捨てるデータも数えます。match式を含む外側の文は、その文の通常のステップも消費します。

forには文の1ステップ、対象の式の通常の評価コスト、実際に開始した各反復の1ステップを数えます。空の本体も予算を消費します。文字列は先頭から一度だけ走査し、各Unicodeスカラー値の読み取りを反復のステップに含めます。`break` 以降の要素は巡回しません。

`push`・`pop` は呼び出しの1ステップに加え、更新する配列の操作前の要素数を数えます。対象への各フィールド・添字アクセスも1ステップ、添字や追加する値の式は通常の評価コストを消費します。入れ子の対象は、代入と同じく更新する各親コンテナの要素・フィールド数も数えます。共有する値を保護するための配列コピーを含む予算なので、長い配列の繰り返し更新も実行上限の対象になります。

文字列連結は1ステップと結果の64バイト単位のステップを消費します。文字列同士の比較は長い側のUTF-8バイト数、添字アクセスは先頭から対象までに読むUnicodeスカラー値の数を数えます。文字列の単独表示は文を含め最低1ステップ、64バイト単位で数えます。`str` は呼び出しと、変換して作る文字列の64バイト単位のステップを消費し、文字列を渡した場合は呼び出しだけです。`len` は配列・文字列とも呼び出しだけで長さを返します。

標準の実行予算は100,000ステップです。繰り返し回数は0〜1,000,000の整数、ブロックの入れ子は64段、式の深さは128段、トークン数は全モジュールを合わせて100,000までです。関数の引数は64個、同時に進行する関数呼び出しは64段までです。構造体は64フィールド、配列は10,000要素、構造体・enum・配列を合わせた型の深さは32層までです。ひとつの値は入れ子のコンテナと値を合わせて100,000セルまでです。共有された値も出現回数ごとに数えます。関数・ブロック・式を組み合わせた実行時の入れ子も256段に制限しています。ゼロ除算、非有限な計算結果、状態の数値オーバーフローはエラーになります。

文字列は1セルとUTF-8の各バイトを数え、コンテナ内で共有された文字列も出現回数ごとに数えます。このため、個々の文字列がサイズ上限以内でも配列・構造体・enum全体の100,000セルを超える場合はエラーになります。

現在の実装は静的な長方形障害物と仮想センサーを持つ2Dシミュレーションです。実機・ROS 2・動的な障害物・加減速・リアルタイム制御には未対応です。

## 開発・検証

```bash
cargo fmt -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo build --release --locked --offline
```

GitHub Actionsでも同じチェックと四角形・関数・単位付き・センサー制御サンプルの実行、可視化・データ経路・モジュール分割・状態制御・作業ログ・作業巡回・計測履歴・ジェネリクス・match式・if式・標準ライブラリのサンプルのHTML生成を設定しています。
成功した実行の `robo-viewer` アーティファクトから、`viewer.html`、`route.html`、`modules.html`、`states.html`、`strings.html`、`tasks.html`、`history.html`、`generics.html`、`match-values.html`、`if-values.html`、`stdlib.html` をダウンロードできます。保持期間は14日です。

ブラウザでの操作確認は追加の検証です。PythonのPlaywrightとChromiumがある環境では、以下で再生・シーク・表示切り替え・画面幅・大きな座標・出力文字列の扱いを検証できます。このクラウド環境では両方を使用できます。Rustの通常のビルド・テストには不要です。

```bash
python3 scripts/test_viewer.py --screenshots target/viewer
```

Chromiumの場所を指定する場合は `--chromium /path/to/chromium`、確認するCLIを変える場合は `--robo /path/to/robo` を付けます。スクリーンショットは `target/viewer/` に迂回経路・スマートフォン表示・作業ログ・作業巡回・計測履歴・ジェネリクス・match式・if式・標準ライブラリの画像として保存します。

- `src/lexer.rs`: トークン化と文字列・数値の解析
- `src/parser.rs`: 構文解析とASTの構築
- `src/modules.rs`: ファイルの読み込み、import・名前空間の解決、モジュールの同一性と読み込み予算
- `src/checker.rs`: 変数スコープ・関数・構造体・enum・配列・物理量の型検査、matchの網羅性
- `src/diagnostics.rs`: ソース行の省略・エスケープとエラー位置の表示
- `src/runtime.rs`: 式と文の評価、実行予算、ロボット状態の更新
- `src/types.rs`: 型・型引数の置換と対応する物理量の計算規則
- `src/generics.rs`: 型パラメータの対応付け、型の展開・深さ・具体化数の検査
- `src/inference.rs`: 型引数の制約の解決と、推論した型引数のASTへの反映
- `src/text.rs`: UTF-8文字列のサイズ制限とUnicodeスカラー値の長さ
- `src/builtins.rs`: 組み込みセンサーの型
- `src/world.rs`: 障害物、前方距離の計測、移動経路の衝突判定
- `src/viewer.rs`、`src/viewer.html`: 実行結果のHTML出力とブラウザでの再生
- `src/main.rs`: ファイル・標準入力を扱うCLI
- `tests/`: 言語仕様とCLIの統合テスト
- `examples/`: 基本文法・データ・センサー制御・モジュール・ジェネリクス・match式・if式・標準ライブラリの実行サンプル
- `stdlib/`: `Option`・`Result` と配列の共通処理
- `docs/`: 入門、言語仕様、初期リリースの到達条件
- `scripts/test_viewer.py`: 任意で実行するブラウザでの検証

ライブラリからは `robo_lang::parse` と `robo_lang::simulate` を使用できます。`simulate` は座標、向き、速度、経過時間、出力ログ、ステップ数、操作ごとの `frames` を返します。各 `Frame` はロボット状態、`Action`、ソース位置と任意のファイル名 `source`、記録時点のステップ数を持ちます。

```rust
let program = robo_lang::parse("move(2); turn(90); move(1);").unwrap();
let result = robo_lang::simulate(&program, 1000).unwrap();
assert!((result.robot.x - 2.0).abs() < 1e-9);
assert!((result.robot.y - 1.0).abs() < 1e-9);
```

障害物を使う場合は `World` と `Obstacle` を作り、`simulate_in_world` に渡します。`World::new` の検出距離と `Obstacle::new` の座標はメートルです。

```rust
use robo_lang::{Obstacle, World, parse, simulate_in_world};

let world = World::new(vec![Obstacle::new(2.0, -1.0, 2.1, 1.0).unwrap()], 10.0).unwrap();
let program = parse("while distance_ahead() > 50cm { move(25cm); }").unwrap();
let result = simulate_in_world(&program, 1000, &world).unwrap();
assert_eq!(result.robot.x, 1.5);
```

同じ `World` と結果を `render_html` に渡すと、ライブラリからもHTMLを生成できます。タイトルにはソース名などを指定します。タイトルと出力はテキストとして扱い、HTMLとして実行しません。

```rust
let html = robo_lang::render_html(&result, &world, "approach.robo").unwrap();
std::fs::write("approach.html", html).unwrap();
```

`World::obstacles()`、`World::sensor_range()`、`Obstacle::bounds()` で世界の設定も参照できます。履歴に合わせて、シミュレーションに使った世界を渡してください。

ライブラリの `Error::render(source_text)` は該当行と `^` を付けた診断を返します。ファイルは自動で読みません。`error.source` が示すソースの文字列を渡してください。従来の `Display` は位置とメッセージのみです。

今後はより多様なセンサーや動作モデル、実機用バックエンドへ拡張できます。
