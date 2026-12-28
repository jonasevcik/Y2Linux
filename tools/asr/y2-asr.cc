// y2-asr: offline speech recognizer for Voice Search.
//
// Loads ZIPA, a speech model that hears any language and writes the sounds it heard in the phonetic
// alphabet (IPA), once, and then answers one request per line:
//   stdin  : path of a 16 kHz mono 16 bit WAV file  (or QUIT)
//   stdout : "READY" once after the model is loaded, then per request
//            "OK <sounds>" (may be empty) or "ERR <reason>"
//            If the model cannot be loaded there is no READY: one "ERR <reason>"
//            line and exit status 1.
// Usage: y2-asr <model folder> [threads]
// The folder holds model.int8.onnx and tokens.txt (ZIPA small, CR-CTC, int8). The sounds come as the model
// writes them, with no space between words.
// Built on sherpa-onnx (Apache-2.0) and ONNX Runtime (MIT).
//
// SPDX-License-Identifier: MIT

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <iostream>
#include <memory>
#include <string>
#include <vector>

#include "sherpa-onnx/csrc/offline-recognizer.h"
#include "sherpa-onnx/csrc/wave-reader.h"

namespace {

// Longer audio is refused: the model is made for short utterances and a long input costs memory and time.
constexpr double kMaxSeconds = 30.0;

double MillisSince(std::chrono::steady_clock::time_point t0) {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count();
}

// One line of output per answer: control characters become spaces.
std::string OneLine(std::string s) {
  for (char &c : s) {
    if (static_cast<unsigned char>(c) < 0x20) c = ' ';
  }
  size_t a = s.find_first_not_of(' ');
  if (a == std::string::npos) return "";
  size_t b = s.find_last_not_of(' ');
  return s.substr(a, b - a + 1);
}

}  // namespace

int main(int argc, char **argv) {
  if (argc < 2) {
    std::fprintf(stderr, "usage: %s <model folder> [threads]\n", argv[0]);
    return 2;
  }
  const std::string dir = argv[1];
  const int threads = argc > 2 ? std::atoi(argv[2]) : 2;

  sherpa_onnx::OfflineRecognizerConfig config;
  config.model_config.zipformer_ctc.model = dir + "/model.int8.onnx";
  config.model_config.tokens = dir + "/tokens.txt";
  config.model_config.num_threads = threads > 0 ? threads : 2;
  config.model_config.provider = "cpu";
  config.decoding_method = "greedy_search";
  if (!config.Validate()) {
    std::printf("ERR model files missing or invalid\n");
    return 1;
  }

  auto t0 = std::chrono::steady_clock::now();
  std::unique_ptr<sherpa_onnx::OfflineRecognizer> recognizer;
  try {
    recognizer = std::make_unique<sherpa_onnx::OfflineRecognizer>(config);
  } catch (...) {
    std::printf("ERR model failed to load\n");
    return 1;
  }
  std::fprintf(stderr, "y2-asr: model loaded in %.0f ms\n", MillisSince(t0));
  std::printf("READY\n");
  std::fflush(stdout);

  std::string line;
  while (std::getline(std::cin, line)) {
    if (!line.empty() && line.back() == '\r') line.pop_back();
    if (line == "QUIT") break;
    if (line.empty()) continue;

    auto t1 = std::chrono::steady_clock::now();
    try {
      int32_t rate = 0;
      bool ok = false;
      std::vector<float> samples = sherpa_onnx::ReadWave(line, &rate, &ok);
      if (!ok || samples.empty()) {
        std::printf("ERR cannot read %s\n", line.c_str());
      } else if (rate != 16000) {
        std::printf("ERR sample rate %d, need 16000\n", static_cast<int>(rate));
      } else if (static_cast<double>(samples.size()) / rate > kMaxSeconds) {
        std::printf("ERR audio longer than %.0f s\n", kMaxSeconds);
      } else {
        auto stream = recognizer->CreateStream();
        stream->AcceptWaveform(rate, samples.data(), static_cast<int32_t>(samples.size()));
        recognizer->DecodeStream(stream.get());
        std::printf("OK %s\n", OneLine(stream->GetResult().text).c_str());
        std::fprintf(stderr, "y2-asr: %.2f s of audio in %.0f ms\n",
                     static_cast<double>(samples.size()) / rate, MillisSince(t1));
      }
    } catch (...) {
      std::printf("ERR recognition failed\n");
    }
    std::fflush(stdout);
  }
  return 0;
}
