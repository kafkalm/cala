import AVFoundation
import CoreImage
import JavaScriptCore
import UIKit

// The desktop test bench and iOS use the same single-frame decoder. Keep the
// pixels on the capture queue and send only the eight digits to the WebView.
final class PairingReader {
    private let side = 384
    private let context = CIContext(options: [.cacheIntermediates: false])
    private let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!
    private let pixels: JSValue
    private let scan: JSValue

    init?() {
        guard let url = Bundle.main.url(forResource: "pairing", withExtension: "js"),
              let source = try? String(contentsOf: url, encoding: .utf8),
              let js = JSContext() else { return nil }
        js.evaluateScript(source)
        guard let pixels = js.evaluateScript("new Uint8ClampedArray(\(side * side * 4))"),
              let scan = js.evaluateScript("data => Pairing.scan({data, width: \(side), height: \(side)})"),
              js.exception == nil else { return nil }
        self.pixels = pixels
        self.scan = scan
    }

    func read(_ image: CIImage) -> String? {
        let extent = image.extent
        let scale = CGFloat(side) / min(extent.width, extent.height)
        let square = image.transformed(by: CGAffineTransform(translationX: -extent.midX, y: -extent.midY))
            .transformed(by: CGAffineTransform(scaleX: scale, y: scale))
            .transformed(by: CGAffineTransform(translationX: CGFloat(side)/2, y: CGFloat(side)/2))
        guard let bytes = JSObjectGetTypedArrayBytesPtr(pixels.context.jsGlobalContextRef, pixels.jsValueRef, nil) else { return nil }
        context.render(square, toBitmap: bytes, rowBytes: side * 4,
                       bounds: CGRect(x: 0, y: 0, width: side, height: side), format: .RGBA8, colorSpace: colorSpace)
        guard let result = scan.call(withArguments: [pixels]), result.isString else { return nil }
        return result.toString()
    }
}

private final class PairingCamera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "now.cala.pairing.camera", qos: .userInitiated)
    private var reader: PairingReader?
    private var lastFrame = CMTime.invalid
    private var result: ((String) -> Void)?

    func start(device: AVCaptureDevice, ready: @escaping () -> Void, result: @escaping (String) -> Void) {
        queue.async { [self] in
            let output = AVCaptureVideoDataOutput()
            guard let input = try? AVCaptureDeviceInput(device: device),
                  session.canAddInput(input), let reader = PairingReader() else { return result("unavailable") }
            session.addInput(input)
            if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }
            guard session.canAddOutput(output) else { return result("unavailable") }
            self.reader = reader
            self.result = result
            output.alwaysDiscardsLateVideoFrames = true
            output.setSampleBufferDelegate(self, queue: queue)
            session.addOutput(output)
            session.startRunning()
            if session.isRunning { ready() } else { result("unavailable") }
        }
    }

    func stop() {
        queue.async { [self] in
            result = nil
            session.stopRunning()
        }
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        let time = CMSampleBufferGetPresentationTimeStamp(buffer)
        guard let result, !lastFrame.isValid || (time - lastFrame).seconds >= 0.15,
              let frame = CMSampleBufferGetImageBuffer(buffer) else { return }
        lastFrame = time
        if let code = reader?.read(CIImage(cvPixelBuffer: frame)) {
            self.result = nil
            result(code)
        }
    }
}

final class PairingScanner: UIViewController {
    private let camera = PairingCamera()
    private let preview = AVCaptureVideoPreviewLayer()
    private let finder = CAShapeLayer()
    private var rotation: AVCaptureDevice.RotationCoordinator?
    private var observation: NSKeyValueObservation?
    private var completion: ((String) -> Void)?
    private let manual = UIButton(type: .system)
    private let heading = UILabel()

    init(title: String, enterCode: String, completion: @escaping (String) -> Void) {
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .fullScreen
        self.completion = completion
        heading.text = title
        var config = UIButton.Configuration.tinted()
        config.title = enterCode
        config.image = UIImage(systemName: "keyboard")
        config.imagePadding = 8
        config.cornerStyle = .capsule
        config.baseForegroundColor = .white
        config.contentInsets = .init(top: 14, leading: 22, bottom: 14, trailing: 22)
        manual.configuration = config
    }

    required init?(coder: NSCoder) { fatalError() }
    override var preferredStatusBarStyle: UIStatusBarStyle { .lightContent }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        preview.session = camera.session
        preview.videoGravity = .resizeAspectFill
        preview.cornerRadius = 28
        preview.masksToBounds = true
        view.layer.addSublayer(preview)
        finder.strokeColor = UIColor.white.cgColor
        finder.lineWidth = 4
        finder.lineCap = .round
        finder.fillColor = nil
        view.layer.addSublayer(finder)
        heading.font = .preferredFont(forTextStyle: .headline)
        heading.textColor = .white
        heading.accessibilityTraits = .header
        manual.addTarget(self, action: #selector(cancel), for: .touchUpInside)
        let close = UIButton(type: .close)
        close.overrideUserInterfaceStyle = .dark
        close.addTarget(self, action: #selector(cancel), for: .touchUpInside)
        for control in [heading, manual, close] {
            control.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(control)
        }
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            close.topAnchor.constraint(equalTo: safe.topAnchor, constant: 4),
            close.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -12),
            close.heightAnchor.constraint(equalToConstant: 44), close.widthAnchor.constraint(equalToConstant: 44),
            heading.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
            heading.centerYAnchor.constraint(equalTo: close.centerYAnchor),
            manual.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
            manual.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -16),
        ])
        NotificationCenter.default.addObserver(self, selector: #selector(cancel), name: UIApplication.didEnterBackgroundNotification, object: nil)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let safe = view.safeAreaLayoutGuide.layoutFrame
        let size = max(0, min(safe.width - 24, manual.frame.minY - heading.frame.maxY - 32, 540))
        let bounds = CGRect(x: safe.midX - size/2, y: (heading.frame.maxY + manual.frame.minY - size)/2, width: size, height: size)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        preview.frame = bounds
        let guide = bounds.insetBy(dx: size * 0.12, dy: size * 0.12)
        finder.frame = view.bounds
        let path = UIBezierPath()
        for x in [guide.minX, guide.maxX] {
            for y in [guide.minY, guide.maxY] {
                let dx: CGFloat = x == guide.minX ? 1 : -1
                let dy: CGFloat = y == guide.minY ? 1 : -1
                path.move(to: CGPoint(x: x + dx * 36, y: y))
                path.addLine(to: CGPoint(x: x + dx * 18, y: y))
                path.addQuadCurve(to: CGPoint(x: x, y: y + dy * 18), controlPoint: CGPoint(x: x, y: y))
                path.addLine(to: CGPoint(x: x, y: y + dy * 36))
            }
        }
        finder.path = path.cgPath
        CATransaction.commit()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard completion != nil else { return }
        guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back) else {
            return finish("unavailable")
        }
        camera.start(device: device, ready: { [weak self] in
            DispatchQueue.main.async { self?.followRotation(device) }
        }, result: { [weak self] result in
            DispatchQueue.main.async { self?.finish(result) }
        })
    }

    // Wait until the preview is connected before applying the initial rotation.
    private func followRotation(_ device: AVCaptureDevice) {
        let rotation = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: preview)
        self.rotation = rotation
        observation = rotation.observe(\.videoRotationAngleForHorizonLevelPreview, options: [.initial, .new]) { [weak self] coordinator, _ in
            let angle = coordinator.videoRotationAngleForHorizonLevelPreview
            DispatchQueue.main.async { self?.preview.connection?.videoRotationAngle = angle }
        }
    }

    @objc private func cancel() { finish("") }
    private func finish(_ result: String) {
        guard let completion else { return }
        self.completion = nil
        camera.stop()
        dismiss(animated: true) { completion(result) }
    }
}
