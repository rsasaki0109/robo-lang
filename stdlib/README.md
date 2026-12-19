# 標準ライブラリ

Roboで書いたデータ処理のモジュールです。型・関数は普通のimportで読み込みます。特別な組み込み型や自動importはなく、ネットワークにもアクセスしません。

入口が `examples/program.robo` にある場合:

```text
import "../stdlib/option.robo" as option;
import "../stdlib/result.robo" as result;
import "../stdlib/array.robo" as array;
```

別のプロジェクトへ持ち出すときは `stdlib/` の3ファイルをまとめてコピーし、入口からの相対パスを指定してください。`array.robo` は同じディレクトリの `option.robo` を読みます。同じファイルへのimportは型の同一性を保つので、配列の参照結果を入口の `option::Option<T>` として使えます。arrayの内部importを入口から参照することはできません。

## option.robo

```text
enum Option<T> { Some(T), None }
```

| API | 結果 |
| --- | --- |
| `is_some<T>(value: Option<T>) -> bool` | `Some` なら `true` |
| `is_none<T>(value: Option<T>) -> bool` | `None` なら `true` |
| `unwrap_or<T>(value: Option<T>, fallback: T) -> T` | `Some` の内容、または代替値 |

```text
let reading: option::Option<distance> = option::Option::None;
move(option::unwrap_or(reading, 0m));
print(option::is_none(reading));
```

## result.robo

```text
enum Result<T, E> { Ok(T), Err(E) }
```

| API | 結果 |
| --- | --- |
| `is_ok<T, E>(value: Result<T, E>) -> bool` | `Ok` なら `true` |
| `is_err<T, E>(value: Result<T, E>) -> bool` | `Err` なら `true` |
| `unwrap_or<T, E>(value: Result<T, E>, fallback: T) -> T` | `Ok` の内容、または代替値 |

```text
let reading: result::Result<distance, string> = result::Result::Err("unavailable");
move(result::unwrap_or(reading, 0m));
match reading {
    result::Result::Ok(value) => { print(value); },
    result::Result::Err(message) => { print(message); },
}
```

`Err` はプログラムが明示的に作るデータです。ゼロ除算・衝突・実行予算の超過を捕捉する例外機構ではありません。

## array.robo

| API | 結果 |
| --- | --- |
| `first<T>(values: [T]) -> option::Option<T>` | 先頭の値。空なら `None` |
| `last<T>(values: [T]) -> option::Option<T>` | 末尾の値。空なら `None` |
| `is_empty<T>(values: [T]) -> bool` | 要素がなければ `true` |

いずれも配列を変更しません。`last` と組み込みの `pop` は動作が違い、`pop` は末尾を削除して空配列では実行時エラーになります。返した配列・構造体などを更新しても元の配列の値は変わりません。

```text
let history: [distance] = [];
let reading: option::Option<distance> = array::last(history);
print(option::unwrap_or(reading, 0m));
push(history, 50cm);
print(option::unwrap_or(array::first(history), 0m));
```

## 型推論と評価

`Option::None` は `T`、`Result::Ok(value)` は `E`、`Result::Err(error)` は `T` が値だけでは決まりません。型注釈か `::<...>` を指定します。型注釈でも両方の型引数が必要です。

空配列は `let values: [distance] = [];` としてから渡すか、`array::first::<distance>([])` のように明示します。`option::unwrap_or(array::last([]), 0m)` は代替値から距離型を推論できます。

関数の引数は呼び出す前に左から順に評価します。`unwrap_or` の代替値も常に評価されます。選択した場合だけ代替処理を実行したいときは、match式の `None` / `Err` の枝にその処理を書いてください。

実行例: [examples/stdlib.robo](../examples/stdlib.robo)。Rustの `cargo test --locked --offline` で、ライブラリ自身と利用例を検証します。
