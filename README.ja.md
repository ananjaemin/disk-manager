<div align="center">

<img src="docs/images/icon.png" width="128" height="128" alt="">

# Disk Manager

**開発用 Mac を圧迫しているものを見つけ、なぜあるのかを示し、許可したものだけを削除します。**

<a href="README.md">English</a> · <a href="README.ko.md">한국어</a> · <a href="README.zh-CN.md">简体中文</a> · <b>日本語</b>

[![License: MIT](https://img.shields.io/badge/license-MIT-0b63ce?style=flat-square)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-0a7890?style=flat-square&logo=apple&logoColor=white)
![Rust](https://img.shields.io/badge/engine-Rust-5a54d0?style=flat-square&logo=rust&logoColor=white)
![Swift](https://img.shields.io/badge/app-Swift-b45c06?style=flat-square&logo=swift&logoColor=white)

</div>

https://github.com/user-attachments/assets/ee785fc4-6687-4b1f-a9b2-e8a96e280259

クリーナーは、どのフォルダがキャッシュかを知っています。しかし、worktree に未 push のコミットが残っていること、スクリプトが古いエミュレータに依存していること、13 GB のフォルダを削除しても残りは共有されていて 3 GB しか空かないことは知りません。

Disk Manager は、削除を提案する**前に**こうした点を確認します。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.en.webp">
  <img src="docs/images/hero-light.en.webp" alt="Disk Manager のウインドウとメニューバーのパネル" width="1000">
</picture>

## 特長

- **開発者のために。** Git worktree、Xcode や Gradle のビルド、シミュレータ、エミュレータ、パッケージのキャッシュ、AI モデルを調べます。
- **項目ごとに説明。** それが何か、誰が使っているか、最後に使われたのはいつか、削除すると何を失うか、どう元に戻すかを示します。
- **慎重。** 削除の直前にもう一度確認し、未保存の作業はバックアップし、記録を残します。
- **正直なサイズ。** ほかのフォルダと共有している部分を除き、確実に空く分だけを数えます。
- **軽量。** メニューバーの使用メモリは約 15 MB で、待機中は CPU をほとんど使いません。
- **すべての Mac を。** SSH でほかの Mac も確認し、整理できます。アカウントもサーバーも不要です。
- **AI の意見は任意。** 何のためのものだったかを一文で伝えます。決めることはありません。

## インストール

macOS 14 以降が必要です。Apple シリコンと Intel の両方の Mac で動きます。

1. [最新リリース](https://github.com/ananjaemin/disk-manager/releases/latest)から **DMG** をダウンロードします。
2. 開いて、**Disk Manager** を「アプリケーション」フォルダへドラッグします。
3. アプリを開きます。開発元を確認できないというメッセージが出たら閉じます。
4. **システム設定 > プライバシーとセキュリティ**を下へスクロールして**このまま開く**をクリックし、続けて**開く**をクリックします。

手順 3 と 4 が必要なのは、有料の Apple Developer アカウントで署名していないためです。Apple の説明は[こちら](https://support.apple.com/en-us/102445)にあります。避けたい場合は[自分でビルド](#自分でビルドする)することもできます。

> [!IMPORTANT]
> 続いて macOS が「書類」などのフォルダを読み取ってよいか尋ねます。更新後にもう一度尋ねることもあります。すぐに答えてください。答えるまで、ほかのプログラムもそのフォルダを読めずに待たされることがあります。

最初の確認はすべてのフォルダを読むため、数分かかります。次からは数秒です。再起動後もメニューバーに表示するには、アプリの設定で **Open at login** をオンにしてください。更新するときは、新しい DMG をダウンロードしてアプリを置き換えます。

### 自分でビルドする

[Xcode](https://developer.apple.com/xcode/) と [Rust](https://rustup.rs) が必要です。手順 3 と 4 は不要になります。

```sh
git clone https://github.com/ananjaemin/disk-manager.git
cd disk-manager
app/install.sh
```

アプリは `/Applications` に入り、ログイン時にメニューバーの項目が自動で起動します。自動起動が不要なら `--no-login` を付けてください。更新するときは、もう一度実行します。

## 調べるもの

| | 「削除して大丈夫」になる条件 |
|---|---|
| **Git worktree** | 変更がなく、マージ済みで、しばらく使われておらず、どのプログラム、コンテナ、コーディングエージェントも使っていない |
| **キャッシュとビルド**: Xcode、Gradle、npm、pnpm、Yarn、Bun、uv、pip、Go、Cargo、CocoaPods、SwiftPM、Homebrew、Playwright、Cypress | 開いているプログラムがなく、1 日以内に使われていない |
| **iOS シミュレータ、Android エミュレータ** | 30 日間使われておらず、スクリプトに名前がない |
| **シミュレータのランタイム** | 実行中のものも、使っているものもない |
| **Hugging Face のモデル** | 自動では判定せず、必ず確認を求めます |

それ以外は理由を添えて確認が必要なものとして表示し、使用中のものには触れません。元のリポジトリ、Docker のデータ、個人のフォルダを提案することはありません。

## 許可なしに削除しません

<table>
<tr>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/confirm-discard-dark.en.webp"><img src="docs/images/confirm-discard-light.en.webp" alt="未保存のファイルを示す削除前の確認" width="380"></picture></td>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/opinion-dark.en.webp"><img src="docs/images/opinion-light.en.webp" alt="AI の意見が付いた項目の詳細" width="380"></picture></td>
</tr>
<tr>
<td valign="top"><b>最後の確認</b><br>何を削除し、何を失うかをそのまま示します。未保存の作業は先にバックアップします。</td>
<td valign="top"><b>事実が先、意見は別</b><br>判定は確認済みの事実だけで行います。AI の考えは意見と明記し、判定を変えません。</td>
</tr>
</table>

- 削除の直前に、項目ごとにもう一度確認します。使用中または変更されていれば、そのまま残します。
- 作業を守るための確認ができないときは、削除しません。
- worktree を削除する前に、未保存のファイルを `~/.local/state/disk-manager/backups` にバックアップし、読み出せることも確かめます。
- ブランチは残ります。どのブランチにもないコミットは `refs/disk-manager/` に保管します。
- ビルドフォルダに紛れた署名キーや git リポジトリを見つけて表示します。
- サブモジュールがある worktree、中に別の worktree やマウントされたディスクがある worktree は削除しません。
- 何をいつ削除し、どう元に戻すかを記録に残します。

削除した項目はゴミ箱に入りません。macOS は自分のユーザーが開いたファイルしか見せないため、root で動くプログラムは、コマンドラインにそのフォルダがあるときだけ気付けます。

## Mac にやさしい

M1 Max で、71 個のフォルダにある 63 項目を測った値です。

| | 時間 | CPU 時間 | メモリ |
|---|---|---|---|
| ふだんの確認 | 約 4 秒 | 2〜3 秒 | 10 MB |
| メニューバー、待機中 | – | 1 分あたり 0.01 秒未満 | 14 MB |
| ウインドウ、表示中 | – | 1 分あたり 0.01 秒 | 約 45 MB |

エンジンは必要なときだけ動き、終わると終了します。何が変わったかを macOS に尋ね、その部分だけを読みます。ウインドウを閉じるとメモリはすべて解放されます。GitHub でプルリクエストを調べるときは `gh` が起動し、一時的に約 60 MB を別に使います。

## ほかの Mac をつなぐ

アプリの中にあるエンジンを別の Mac に一度コピーします。更新したあとも、もう一度コピーしてください。

```sh
scp "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" mini.local:.local/bin/
```

続いて[設定](#設定)の `hosts` に追加すると、サイドバーとメニューバーに表示されます。接続にはご自身の SSH キーを使い、削除前の確認はそれぞれの Mac が行います。

## AI の意見

AI を接続するまでは無効です。アプリの **Settings > AI opinions > Connect…** で Anthropic、OpenAI、Ollama、その他のサーバーから選び、キーを貼り付けて、モデルを選びます。アプリが先に試し、使えたときだけ保存します。Ollama は自分の Mac で動き、キーは不要です。外部に送信するのは、名前に “cloud” が付くモデルだけです。

- **送るもの:** 名前、パス、コミット・プルリクエスト・エージェントのセッションのタイトル、未保存のファイルの名前、判定の理由。ファイルの**中身は決して送りません。**
- 意見が判定を変えたり、チェックを付けたり、何かを削除したりすることはありません。
- 回答は 2 週間保存され、新しい項目と変わった項目だけを尋ねます。料金はご自身のアカウントに請求されます。
- **キー**は macOS のキーチェーンに保存し、入力時に選んだサーバーにだけ送ります。ファイルに置いたキーと同じく、ご自身の権限で動くプログラムからは読めますが、ディスク上では暗号化されています。
- その他のサーバーは、OpenAI 形式（末尾が `/chat/completions` のアドレス）か Anthropic 形式（`/messages`）なら使えます。アプリを使わない場合は[設定](#設定)に `ai` を自分で書きます。そのとき `keyFile` には、キーだけを入れたファイルの場所を書きます。

これと、ご自身の `gh` によるプルリクエストの確認を除き、何も Mac の外に出ません。

## ターミナルとコーディングエージェント

コマンドラインのプログラムはアプリの中にあります。`PATH` にあるフォルダへリンクしてください。

```sh
ln -s "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" ~/.local/bin/

disk-manager scan                    # 調べて説明するだけで、削除はしません
disk-manager show worktree-1a2b3c    # 1 つの項目のすべての情報
disk-manager clean <plan> <id>...    # もう一度確認し、尋ねてから削除します
disk-manager log <text>              # 何を削除し、どう元に戻すか
```

プログラムから使うときは `--json`、別の Mac で実行するときは `--host mini` を付けます。コーディングエージェントに任せるなら、
[`skills/disk-manager/SKILL.md`](skills/disk-manager/SKILL.md) を読ませてください。コマンドラインは 1024³ バイト、アプリはシステム設定と
同じく 1000³ バイトを 1 GB と数えます。

## 設定

`~/.config/disk-manager/config.json` に書きます。すべて任意です。

```json
{
  "repoRoots": ["~/Developer"],
  "referenceRoots": ["~/scripts"],
  "protect": ["~/Developer/keep-this"],
  "idleDays": { "worktree": 3, "device": 30, "runtime": 60 },
  "hosts": { "mini": { "ssh": "mini.local", "command": "~/.local/bin/disk-manager" } },
  "ai": {
    "url": "https://api.example.com/v1/chat/completions",
    "model": "some-model",
    "keyFile": "~/.config/disk-manager/ai-key"
  }
}
```

| | |
|---|---|
| `repoRoots` | git リポジトリを探すフォルダ |
| `referenceRoots` | スクリプトのあるフォルダ。ここに名前が出てくるシミュレータ、エミュレータ、モデルは未使用とみなしません |
| `protect` | このフォルダとその中身は提案しません |
| `idleDays` | 何日使われていなければよいか |

## テーマ

6 種類あり、それぞれにライトとダークがあります。アプリの表示は今のところ英語と韓国語です。

<img src="docs/images/themes.webp" alt="6 種類のテーマ" width="1000">

## アンインストール

アプリの設定で「Open at login」をオフにし、メニューバーの項目を終了してから、アプリをゴミ箱に入れてください。設定は`~/.config/disk-manager`、記録とバックアップは `~/.local/state/disk-manager` にあります。

## 開発

```sh
cd engine && cargo test && cargo clippy --all-targets
cd app && swift test        # 先にエンジンを --release でビルドしておきます
app/pictures.sh             # このページの画像を描きます
app/release.sh              # DMG を作ります
```

`engine/` は、探し、確認し、削除する Rust のプログラムです。`app/` にはウインドウ（SwiftUI）とメニューバーの項目（AppKit）があります。
安全に削除するための規則は [`AGENTS.md`](AGENTS.md) にあります。バグ報告とプルリクエストを歓迎します。

## ライセンス

[MIT](LICENSE)。アプリに含まれるライブラリのライセンスは、アプリの設定で確認できます。
