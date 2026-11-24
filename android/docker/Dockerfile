# Builds the Android app: JDK, Android SDK + NDK, Gradle and Rust with the
# Android targets. Used by ../../build.py (target apk). Building the image
# accepts the Android SDK licenses (sdkmanager --licenses).
FROM rust:1-trixie

RUN apt-get update \
 && apt-get install -y --no-install-recommends openjdk-21-jdk-headless unzip librsvg2-bin \
 && rm -rf /var/lib/apt/lists/*

ENV ANDROID_HOME=/opt/android-sdk
ARG CMDLINE_TOOLS=11076708
RUN curl -fsSL -o /tmp/tools.zip \
      "https://dl.google.com/android/repository/commandlinetools-linux-${CMDLINE_TOOLS}_latest.zip" \
 && mkdir -p "$ANDROID_HOME/cmdline-tools" \
 && unzip -q /tmp/tools.zip -d "$ANDROID_HOME/cmdline-tools" \
 && mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest" \
 && rm /tmp/tools.zip

ARG NDK=27.2.12479018
RUN yes | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --licenses >/dev/null \
 && "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" \
      "platforms;android-35" "build-tools;35.0.0" "platform-tools" "ndk;$NDK" >/dev/null \
 && chmod -R a+rX "$ANDROID_HOME"
ENV ANDROID_NDK_HOME=$ANDROID_HOME/ndk/$NDK

RUN rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

ARG GRADLE=8.11.1
RUN curl -fsSL -o /tmp/gradle.zip "https://services.gradle.org/distributions/gradle-${GRADLE}-bin.zip" \
 && unzip -q /tmp/gradle.zip -d /opt \
 && mv "/opt/gradle-${GRADLE}" /opt/gradle \
 && rm /tmp/gradle.zip
ENV PATH=/opt/gradle/bin:$PATH
