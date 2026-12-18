import AVFoundation
import Foundation
import Speech

// The renderer sends mono 16 kHz Int16 samples over stdin. Audio stays in memory.
@main
struct AppleSpeech {
    static func main() async throws {
        guard #available(macOS 26.0, *), SpeechTranscriber.isAvailable else {
            print("[]")
            return
        }
        let installed = await SpeechTranscriber.installedLocales
        guard let id = CommandLine.arguments.dropFirst().first else {
            let data = try JSONEncoder().encode(installed.map(\.identifier).sorted())
            FileHandle.standardOutput.write(data)
            return
        }
        guard let locale = installed.first(where: { $0.identifier == id }) else { exit(1) }
        let pcm = FileHandle.standardInput.readDataToEndOfFile()
        let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: false)!
        let module = SpeechTranscriber(locale: locale, preset: .transcription)
        let analyzer = SpeechAnalyzer(modules: [module])
        let input = AsyncStream<AnalyzerInput> { stream in
            for offset in stride(from: 0, to: pcm.count, by: 8192) {
                let end = min(offset + 8192, pcm.count)
                let frames = AVAudioFrameCount((end - offset) / 2)
                let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames)!
                buffer.frameLength = frames
                pcm.copyBytes(to: UnsafeMutableRawBufferPointer(start: buffer.int16ChannelData![0], count: Int(frames) * 2), from: offset..<end)
                stream.yield(AnalyzerInput(buffer: buffer))
            }
            stream.finish()
        }
        async let transcript = readText(module)
        _ = try await analyzer.analyzeSequence(input)
        try await analyzer.finalizeAndFinishThroughEndOfInput()
        print(try await transcript)
    }

    @available(macOS 26.0, *)
    static func readText(_ module: SpeechTranscriber) async throws -> String {
        var text = ""
        for try await result in module.results where result.isFinal {
            text += String(result.text.characters)
        }
        return text
    }
}
