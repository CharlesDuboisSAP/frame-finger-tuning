# Frame Finger Tuning

[English](README.md) · [简体中文](README.zh.md) · **日本語**

[Windows x64 版 v0.5.8 をダウンロード](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases/download/v0.5.8/FrameFingerTuning-0.5.8.exe) · [リリース一覧](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases)

Steam Frame 純正コントローラーの静電容量センサーを使い、両手の指を滑らかに曲げ伸ばしできるようにします。ヘッドセット内で 10 本の指を調整できます。単体で遊ぶ場合も、Steam Link 経由で手の骨格入力に対応した PCVR ゲームを遊ぶ場合も使用できます。

Forked from [wassan0330/frame-finger-correction](https://github.com/wassan0330/frame-finger-correction)。[SgZincanya/frame-finger-tuning の 52939fd](https://github.com/SgZincanya/frame-finger-tuning/tree/52939fdc35733182d1205a64240cadfd9cc5b42d) をベースに開発した、Valve とは独立したコミュニティプロジェクトです。Windows 実行ファイルは未署名です。

## v0.5.9-test.1

コントローラーがスリープ中でも、ダッシュボードを開いたままでも導入できます。[Windows テスト版をダウンロード](https://github.com/WhitefoxQAQ/frame-finger-tuning/raw/refs/tags/v0.5.9-test.1/FrameFingerTuning-0.5.9.exe)。上の安定版は 0.5.8 です。

有効な基準姿勢があれば再利用します。OpenVR から左右の手を開いた姿勢と握った姿勢を取得できなくても、導入とペアリングは続行します。ヘッドセットのアプリを起動したままにすると、自動で再試行します。待機中は標準の手の動きを使い、ドライバーが基準姿勢を読み込むと設定済みの補正に切り替わります。再導入は不要です。

待機状態が続くときは PC で **版を確認** を押し、**実行ログ** をコピーしてください。直近の試行について、OpenVR インターフェース、対象の手と姿勢、エラーコード、所要時間を確認できます。

## 0.5.8 · 指の平滑化

0.5.8 のインストーラーでヘッドセットを更新してください。「簡単キャリブレーション」または「詳細設定」の下にある **指の平滑化** をタップまたはドラッグします。両手に適用され、離すと保存されます。

- **0%** は平滑化を無効にし、調整と指の連動補正を維持します。青いバーは生の入力です。
- **40%** が初期値です。静止時の揺れを抑え、速い動きにはすばやく追従します。
- **100%** は最も滑らかで、遅延も大きくなります。

[参考プロジェクト](https://github.com/ShigemoriYuuya/roy-controller-finger-smoother/tree/6a57896f0f09611c76be835c1b159e6c5fd28917) の One Euro 方式を参考に、骨格の生成前に指ごとの曲げ量と親指の位置を処理します。測定用データ、標準入力と PC 側の 100 Hz 補間は変更しません。

## 導入方法

1. PCVR を使う場合は Windows x64 に SteamVR をインストールします。初回設定がまだなら一度起動し、設定を済ませてください。その後は終了して構いません。
2. PC とヘッドセットを同じ信頼できる LAN に接続し、[Valve の設定ガイド](https://partner.steamgames.com/doc/steamhardware/steamframe/setup) に従って SSH を有効にします。`steamos` のパスワードを設定します。
3. リリースの **EXE ファイル** を起動します。検出されたアドレスを選択するか、ヘッドセットの IPv4 アドレスを入力します。複数の接続先が同じ機器を指す場合があります。初回は SSH の指紋を確認してください。
4. パスワードを入力して **まとめて導入・更新** を選びます。導入状況とペアリングを確認し、必要に応じてヘッドセットを更新して SteamVR を再起動し、PC ドライバーの登録とペアリングを行います。再起動すると配信が切断されます。単体で使う場合は「ヘッドセットのみ」を選びます。
5. ヘッドセットで Steam Link を開始します。両方のパネルを閉じ、PC 側で両手の同期を確認します。PC のウィンドウは閉じられます。ヘッドセット側のアプリは終了せず、パネルだけ閉じてください。

![PC の導入画面。アドレスは表示例です](docs/desktop-jp.png)

**プライバシー**　自動検出にはローカルの名前解決、Steam の通知履歴、前回のペアリング先を使います。接続先はご自身で確認してください。「保存する」は初期状態でオフです。保存先は Windows 資格情報マネージャーで、接続時にアドレスと指紋を照合します。「保存情報を削除」で消去できます。同期用のペアリング情報は Windows DPAPI で別途保護します。

## ヘッドセットでの調整

| 手順 | 操作 |
| --- | --- |
| 開いた位置 | トリガーを離し、親指を浮かせます。3 秒間で準備し、楽に手を開いて 1.5 秒間保持します。同じ画面での再試行は未完了の指だけが対象です。 |
| 握った位置 | 親指は普段の位置、人差し指はトリガー、中指はグリップに置きます。薬指は少し上、小指は少し下に置き、2 秒間で準備して自然に 1.5 秒間握ります。 |
| 薬指と小指の連動 | 片方がつられて動くときは、まず薬指だけ、次に小指だけを曲げます。反対の指は離します。両方成功した手では簡易モードの 25% の代わりに測定値を使います。 |
| 詳細設定 | 青は入力、灰色は基準値、黄色は有効な閾値、赤は最大値、緑は出力です。青いバーで基準値を調整し、「最大」で指ごとの最大値を測定できます。 |

![調整パネルの表示例](docs/headset-jp.png)

指をゆっくり半分曲げて止め、親指でレスト、スティック、ボタンに順番に触れてください。浮かせると親指は開き、横位置は次に触れるまで保持されます。表示上の 0 mm はそれぞれ −16、−2、+25 mm の仮想位置です。空中の三次元位置は測定できません。

## 仕組み

- **入力とゼロ点**　[C++ の入力処理](src/correction/frame-finger-bank.hpp) がコントローラーを識別し、各指の範囲を管理します。ゼロ点の測定中は、静電容量が変化しなくても同じ手から新しい骨格フレームが届いていれば安定した値を採用できます。
- **骨格の生成**　[Rust の入力処理](src/curl/channels.rs) は生の値からゼロ点を引き、有効範囲で割って 0〜1 に制限します。[連動補正](src/curl/separation.rs) は弱い側の信号から隣の指の影響を差し引きます。[親指の位置推定](src/curl/thumb.rs) は 3 領域の信号から付け根のローカル Y 軸まわりの回転を求め、[基準姿勢の補間](src/curl/poses.rs) と組み合わせます。
- **PCVR 同期**　[ヘッドセットのサービス](scripts/auto-host.py) は Steam Link の接続先と一致するペアリング済み PC に TLS で送信します。[受信側](scripts/interpolate.rs) は 12 ms のバッファを使い、100 Hz を目標に補間します。75 ms 以上更新がなければ古い値の使用を停止します。ゲームの描画速度やセンサーの測定頻度とは異なります。
- **登録**　SteamVR の起動中は [OpenVR Applications](scripts/autostart.rs)、停止中は [設定ファイルの更新](scripts/pc_config.rs) によって自動起動を登録します。ドライバー登録には SteamVR の `vrpathreg` を使用します。

## 互換性と復元

使用可能な OpenVR インターフェースとコントローラーの入力を確認します。SteamVR とヘッドセット OS のバージョンは照合しません。実行ログをコピーすると、直近の SteamVR バージョンが診断用に含まれます。内部インターフェースの変更によって追跡に影響が出る場合があります。ボタン操作やアバター独自の設定によって手の表示が異なることがあります。

- 手が動かない場合は両コントローラーを起動し、パネルを閉じて同期を確認します。不具合の報告には「実行ログ」の要約とバージョン、モード、再現手順を添えてください。パスワードやペアリング情報の共有は避けてください。
- 無効化しても調整結果とペアリングは残ります。アンインストールすると両側のドライバー登録、この PC のペアリング、選択したアドレスの資格情報を削除し、この派生版の調整値のみ保持します。ヘッドセットの SteamVR が再起動します。PC 側も起動中なら再起動してください。ヘッドセット側の削除は他の PC にも影響します。

## ビルドとテスト

Linux ARM64 で Rust、C++17、Python 3.11 以降、OpenSSL、Cairo、EGL、OpenGL、pkg-config、binutils と SteamVR SDK を用意します。必要なら `STEAMVR_ROOT` と `OPENVR_HEADERS` を指定し、`sh scripts/build-headset.sh` を実行します。生成した ARM64 アーカイブを Windows のソース直下にコピーします。

Windows x64 では Rust MSVC、Visual Studio C++ Build Tools と Windows SDK を用意し、次のコマンドを実行します。出力先は `build/windows/` です。

```powershell
cargo fetch --locked
.\scripts\build-windows.ps1 -HeadsetPackage .\FrameFingerTuning-ARM64.tar.gz
```

[MIT ライセンス](LICENSE) · [出典](NOTICE.md) · [OpenVR ライセンス](third_party/openvr-driver/LICENSE) · [サードパーティの表示](scripts/THIRD-PARTY-NOTICES.txt)
