# Robo入門

Roboでは変数・関数・データ型でプログラムを組み立て、必要なところでロボット操作を呼びます。ここでは実機を使わず、2Dシミュレータで実行します。

## 1. 実行する

[READMEの環境準備](../README.md#実行する) に従ってRustを有効にし、リポジトリのルートでビルドします。

```bash
cargo build --release --locked --offline
./target/release/robo examples/square.robo
```

次のコードを `target/hello.robo` に保存してください。`target/` はビルドで作られ、Gitには追加されません。

```robo
let step: distance = 50cm;
move(step);
turn(90deg);
move(step);
print("Hello, Robo!");
```

```bash
./target/release/robo --check target/hello.robo
./target/release/robo target/hello.robo
./target/release/robo --html target/hello.html target/hello.robo
```

最終位置は `x=0.500 y=0.500`、向きは90度、シミュレーション時間は1秒になります。移動前の速度は1m/sです。生成したHTMLをブラウザで開くと操作ごとの状態を再生できます。HTMLの出力先は新しいファイルにしてください。

## 2. 値を計算して選ぶ

次のプログラムは関数を通して距離を選び、反復して使います。

```robo
fn choose<T>(condition: bool, a: T, b: T) -> T {
    return if condition { a } else { b };
}

let enabled = true;
let step = choose(enabled, 25cm, 0m);
repeat 2 { move(step); }
print("travelled: " + str(position_x()));
```

`T` は引数から距離型になります。`if` 式は選んだ枝だけを評価し、両枝を同じ型として検査します。結果は `travelled: 0.5m` です。複数の文を条件付きで実行する場合は `if enabled { move(step); print("moved"); }` のようなif文を使います。

## 3. データと失敗を扱う

値がない場合を `enum` で表すと、処理し忘れた場合を型検査で見つけられます。

```robo
enum Reading { Available(distance), Missing }

fn travel(reading: Reading) -> distance {
    return match reading {
        Reading::Available(value) => value,
        Reading::Missing => 0m,
    };
}

let readings = [Reading::Available(25cm), Reading::Missing, Reading::Available(50cm)];
for reading in readings { move(travel(reading)); }
print(position_x());
```

最終位置は0.75mです。`Missing` の枝を消すと、実行前に網羅性エラーになります。配列は同じ型の値を保持し、for変数にはその要素型が付きます。

## 4. 配列を更新する

```robo
struct Sample { position: distance, at: duration }
let history: [Sample] = [];
for step in [25cm, 50cm] {
    move(step);
    push(history, Sample(position: position_x(), at: elapsed()));
}
let latest = pop(history);
print(latest.position);
print(len(history));
```

最新の位置は0.75m、取り出した後の要素数は1です。空配列の `pop` はエラーになります。空でも安全に末尾を参照したい場合は [標準ライブラリ](../stdlib/README.md) の `array::last` を使います。

## 5. 複数ファイルと標準ライブラリ

`import` は読み込む側のファイルからの相対パスです。`examples/stdlib.robo` は `../stdlib/option.robo`・`result.robo`・`array.robo` を読み、値の有無と成功・失敗を扱います。

```bash
./target/release/robo --check examples/stdlib.robo
./target/release/robo examples/stdlib.robo
```

ファイルを分ける例は [examples/modules/main.robo](../examples/modules/main.robo) にあります。import先には型・関数・importだけを置き、起動時の実行文は入口にまとめます。

## エラーを直す

`move(1s);` は距離を受け取る位置に時間を書いているため、型エラーです。

```text
-:1:6: expected number or distance, got duration
1 | move(1s);
  |      ^
```

行・列と `^` がエラーの位置を示します。`--check` は実行しないので、ゼロ除算・空配列の取り出し・障害物との衝突は実行時に検出します。失敗した実行では最終状態やHTMLを成功結果として出力しません。

次に [言語仕様](language.md) で型・評価順序・制限を確認し、[examples](../examples) のセンサー制御や状態管理に進めます。このページの `robo` コードブロックはRustのテストで実行しています。
