import AVFoundation
import SwiftUI

/// Gauss Keyboard iOS/iPadOS Container App:
/// - Manages shared App Group preferences (`group.com.gausskeyboard.shared`, zero secrets).
/// - Hosts the optional pre-activated `AVAudioEngine` background voice session with
///   Darwin Notification IPC back to `GaussKeyboardExtension` (no-jump dictation while active).
@main
struct GaussApp: App {
    @StateObject private var voiceSession = GaussContainerVoiceSession()

    var body: some Scene {
        WindowGroup {
            GaussSettingsView(voiceSession: voiceSession)
                .onOpenURL { url in
                    if url.scheme == "gausskeyboard" && url.host == "voice-start" {
                        voiceSession.startCapture()
                    }
                }
        }
    }
}

/// Shared App Group preferences store (secret-free).
final class GaussSharedSettings: ObservableObject {
    static let appGroupId = "group.com.gausskeyboard.shared"
    private let defaults = UserDefaults(suiteName: appGroupId) ?? .standard

    @Published var hapticsEnabled: Bool {
        didSet { defaults.set(hapticsEnabled, forKey: "haptics_enabled") }
    }
    @Published var flickSubLabels: Bool {
        didSet { defaults.set(flickSubLabels, forKey: "flick_sub_labels") }
    }
    @Published var swipeEnabled: Bool {
        didSet { defaults.set(swipeEnabled, forKey: "swipe_enabled") }
    }
    @Published var voiceRegister: String {
        didSet { defaults.set(voiceRegister, forKey: "voice_register") }
    }
    @Published var voiceFillerCleanup: Bool {
        didSet { defaults.set(voiceFillerCleanup, forKey: "voice_filler_cleanup") }
    }

    init() {
        self.hapticsEnabled = defaults.object(forKey: "haptics_enabled") as? Bool ?? true
        self.flickSubLabels = defaults.object(forKey: "flick_sub_labels") as? Bool ?? true
        self.swipeEnabled = defaults.object(forKey: "swipe_enabled") as? Bool ?? true
        self.voiceRegister = defaults.string(forKey: "voice_register") ?? "raw"
        self.voiceFillerCleanup = defaults.object(forKey: "voice_filler_cleanup") as? Bool ?? true
    }
}

/// Container-app `AVAudioEngine` voice capture & App Group Darwin Notification IPC scaffold.
/// Keeps audio capture inside the container app so the keyboard extension stays under the
/// strict iOS Jetsam memory ceiling (`<= 25 MB` RSS).
final class GaussContainerVoiceSession: ObservableObject {
    private static let darwinVoiceTranscriptName = "com.gausskeyboard.voice.transcript" as CFString

    @Published var isRecording: Bool = false
    @Published var rmsLevel: Float = 0.0
    @Published var statusText: String = "대기 중"

    private let audioEngine = AVAudioEngine()
    private let defaults = UserDefaults(suiteName: GaussSharedSettings.appGroupId) ?? .standard

    func requestMicPermission() {
        AVAudioSession.sharedInstance().requestRecordPermission { [weak self] granted in
            DispatchQueue.main.async {
                self?.statusText = granted ? "마이크 권한 허용됨" : "마이크 권한이 필요합니다"
            }
        }
    }

    func startCapture() {
        guard !isRecording else { return }
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playAndRecord, mode: .measurement, options: [.duckOthers, .allowBluetooth])
            try session.setActive(true)
            let inputNode = audioEngine.inputNode
            let format = inputNode.outputFormat(forBus: 0)
            inputNode.removeTap(onBus: 0)
            inputNode.installTap(onBus: 0, bufferSize: 1600, format: format) { [weak self] buffer, _ in
                guard let ch = buffer.floatChannelData?[0] else { return }
                let count = Int(buffer.frameLength)
                guard count > 0 else { return }
                var sum: Float = 0
                for i in 0..<count { sum += ch[i] * ch[i] }
                let rms = sqrt(sum / Float(count))
                DispatchQueue.main.async { self?.rmsLevel = rms }
            }
            audioEngine.prepare()
            try audioEngine.start()
            isRecording = true
            statusText = "🎙 녹음 중 (백그라운드 음성 세션 활성)"
        } catch {
            statusText = "오디오 세션 시작 실패: \(error.localizedDescription)"
        }
    }

    func stopAndPublishTranscript(_ transcript: String) {
        audioEngine.inputNode.removeTap(onBus: 0)
        audioEngine.stop()
        isRecording = false
        rmsLevel = 0.0

        let trimmed = transcript.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            statusText = "녹음 중지됨"
            return
        }
        defaults.set(trimmed, forKey: "pending_voice_transcript")
        defaults.synchronize()
        CFNotificationCenterPostNotification(
            CFNotificationCenterGetDarwinNotifyCenter(),
            CFNotificationName(Self.darwinVoiceTranscriptName),
            nil,
            nil,
            true
        )
        statusText = "전사 결과를 키보드로 전달했습니다"
    }
}

struct GaussSettingsView: View {
    @StateObject private var settings = GaussSharedSettings()
    @ObservedObject var voiceSession: GaussContainerVoiceSession
    @State private var testText: String = ""

    private let registers: [(String, String)] = [
        ("raw", "원문"),
        ("polite", "해요"),
        ("formal", "합쇼"),
        ("brief", "보고"),
        ("casual", "반말"),
    ]

    var body: some View {
        NavigationView {
            Form {
                Section(header: Text("Gauss Keyboard")) {
                    Text("Pure-Rust offline keyboard · 43 locales · 28 layouts · Zero C++ runtime")
                        .font(.footnote)
                        .foregroundColor(.secondary)
                    TextEditor(text: $testText)
                        .frame(minHeight: 80)
                }

                Section(header: Text("Typing & Gestures")) {
                    Toggle("Haptic Feedback", isOn: $settings.hapticsEnabled)
                    Toggle("Flick Sub-Labels", isOn: $settings.flickSubLabels)
                    Toggle("Swipe / Glide Typing", isOn: $settings.swipeEnabled)
                }

                Section(header: Text("Voice & Gauss Register")) {
                    Toggle("Offline Filler Cleanup (어…/음…)", isOn: $settings.voiceFillerCleanup)
                    Picker("Default Register", selection: $settings.voiceRegister) {
                        ForEach(registers, id: \.0) { id, label in
                            Text(label).tag(id)
                        }
                    }
                    Button("Request Microphone Permission") {
                        voiceSession.requestMicPermission()
                    }
                    HStack {
                        Text(voiceSession.statusText)
                            .font(.footnote)
                            .foregroundColor(.secondary)
                        Spacer()
                        Button(voiceSession.isRecording ? "Stop" : "Start Voice Session") {
                            if voiceSession.isRecording {
                                voiceSession.stopAndPublishTranscript("")
                            } else {
                                voiceSession.startCapture()
                            }
                        }
                    }
                }
            }
            .navigationTitle("Gauss Keyboard")
        }
    }
}
