/** Hands over what the microphone hears, 100 ms at a time. It runs in the audio thread, without imports. */
class Microphone extends AudioWorkletProcessor {
  constructor() {
    super();
    this.block = new Float32Array(sampleRate / 10);
    this.length = 0;
  }

  process([input]) {
    const samples = input[0];
    if (!samples) return true;
    for (const sample of samples) {
      this.block[this.length++] = sample;
      if (this.length < this.block.length) continue;
      this.port.postMessage(this.block);
      this.length = 0;
    }
    return true;
  }
}

registerProcessor("microphone", Microphone);
