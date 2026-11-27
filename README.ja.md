# PadScope

**つないだゲームパッドが、Linux でどう認識され、どう反応するかを確かめる。**

Rust と [kargui](https://github.com/dikmri/kargui) で作ったネイティブのゲームパッド診断ツールです。ゲームを起動せずに、ボタンの反応、スティックの戻り、振動まで確認できます。

[English](README.md) · [ビルドと起動](#ビルドと起動) · [表示言語](#表示言語) · [接続テスト](#接続テスト) · [軽さと速さ](#軽さと速さ)

<img src="docs/screenshots/input-monitor.png" width="660" alt="GameSir Tegenaria Lite を接続した PadScope の入力モニター。ボタン配置と入力の確認数を表示">

## できること

| 画面 | 確認できること |
| --- | --- |
| 入力モニター | ボタン、十字キー、スティック、トリガーの反応をパッドの位置図に表示。受信イベント数と反応を確認した入力数も見られます。 |
| アナログ | 左右スティックの位置を座標と図で表示し、トリガーの押し込み量も表示。デッドゾーンの調整は表示だけに反映されます。 |
| イベントログ | 直近 256 件の入力を新しい順に表示。Linux の入力コード、値、読み取り開始からの経過時間を確認できます。 |
| 接続診断 | 接続方式、ドライバー、デバイスノード、アクセス権、軸の観測範囲を表示。接続テストと振動テストもここから実行できます。 |

## ビルドと起動

Linux デスクトップと **Rust 1.95 以降**が必要です。Wayland（Hyprland）で動作を確認しています。kargui には X11 バックエンドもありますが、PadScope の実機確認は Wayland で行っています。

Debian / Ubuntu での準備例:

```sh
sudo apt install git build-essential pkg-config libfontconfig1-dev libxkbcommon0 fonts-noto-cjk
```

```sh
git clone https://github.com/dikmri/padscope.git
cd padscope
cargo build --locked --release --bin padscope
./target/release/padscope
```

USB で接続するか、Linux の設定で Bluetooth のペアリングを済ませてください。抜き差しは自動検出され、複数台つないだ場合は上部で対象を選べます。

## 表示言語

kargui を通じて Linux の表示言語に従います。対応言語は英語と日本語で、それ以外では英語になります。起動時に指定して切り替えることもできます。

```sh
LANGUAGE=en ./target/release/padscope
LANGUAGE=ja ./target/release/padscope
```

## 接続テスト

**接続診断 → テスト開始**を開きます。順番は自由です。

1. ボタンと十字キーを押して離す。
2. 左右のスティックを各方向の端まで倒し、中央に戻す。
3. トリガーを最後まで押して離す。

検査対象の入力をすべて確認すると **PASS** になります。「項目一覧」で残りを確認できます。対象は接続中の機器が Linux に公開する入力から決まり、振動や独立した入力として届かない本体機能は合否に含めません。

<img src="docs/screenshots/connection-test.png" width="460" alt="接続テストの検査項目一覧。十字キー、ボタン、スティックごとに進捗が分かる">

## 対応機種と振動

- **GameSir Tegenaria Lite**：実機に合わせた前面イラストと入力配置。USB の Xbox モード（Linux 標準の `xpad`）で入力と振動を確認しました。M・CAPTURE・背面ボタンは、独立した入力が届かない場合は個別に判定できません。
- **その他のゲームパッド**：Linux がゲームパッドとして認識し、入力ノードを読み取れる機器は汎用レイアウトで扱います。ほかの機種での実機検証は未実施です。
- **振動**：`FF_RUMBLE` を公開する書き込み可能な `evdev` デバイスが必要です。「両方」「強モーター」「弱モーター」から 350 ms の振動を要求します。振動したかは手元で確認してください。Tegenaria Lite で振動が出ない場合は、HOME と左側の X を同時に約 2 秒押して Xbox モードに切り替え、再接続を待ちます。

PadScope は既存のカーネルドライバーを使用します。`evdev`（`/dev/input/event*`）を優先し、読み取れないときは利用可能な `joydev`（`/dev/input/js*`）に切り替えます。`joydev` では振動できません。ドライバーやファームウェアを変更することもありません。

パッドは検出されるのに操作が見えない場合は、「接続診断 → 接続とアクセス権」でノードとエラーを確認してください。普段は一般ユーザーで起動し、権限が不足する場合は対象デバイスの udev 設定やセッション ACL を確認します。

## 軽さと速さ

入力と抜き差しをイベントで処理し、入力が集中しても更新をまとめて描画します。GUI はブラウザーを同梱せず、kargui のネイティブウィンドウを使います。

初回測定：Core i5-6300U、Linux x86-64 / Wayland（Hyprland）、USB ゲームパッド 1 台、リリースビルド（測定時の依存：crates.io の kargui 0.4.0）。

| 指標 | 実測値 |
| --- | ---: |
| プロセス起動からウィンドウが開くまで | 中央値 **82 ms**（ウォーム起動 5 回、75–109 ms） |
| アイドル時のメモリ | RSS **30.3 MiB**（PSS 20.6 MiB） |
| アイドル時の CPU | 1 コア換算で **0.020%**（5 秒間） |
| リリース実行ファイル | **13.8 MiB**（未 strip） |

単一環境での測定で、コールド起動や入力から描画までの遅延は測定していません。

## 開発

```sh
cargo test --locked --release --bin padscope
```

kargui は、接続テストのスクロール時に古い描画が残る不具合の修正（[kargui #2](https://github.com/dikmri/kargui/pull/2)）を含む上流コミットに固定しています。公開済みの crates.io 版 0.4.0 にはこの修正が含まれていません。
