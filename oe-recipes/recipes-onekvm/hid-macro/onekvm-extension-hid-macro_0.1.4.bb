SUMMARY = "OneKVM Flipper BadUSB HID macro extension"
LICENSE = "MIT"
LIC_FILES_CHKSUM = "file://LICENSE;md5=8a5a0a588995e3e2c2bfa68f5413df57"
PR = "r1"
ONEKVM_COMPONENT_GIT_URI ??= "git://github.com/onekvm/onekvm-extension-hid-macro.git;protocol=https;branch=main"
ONEKVM_COMPONENT_SRCREV ??= ""
SRC_URI = "${ONEKVM_COMPONENT_GIT_URI}"
SRCREV = "${ONEKVM_COMPONENT_SRCREV}"
require onekvm-extension-hid-macro-crates.inc
inherit cargo cargo-update-recipe-crates onekvm-extension
ONEKVM_EXTENSION_ID = "hid-macro"
ONEKVM_EXTENSION_API_VERSION = "2"
RDEPENDS:${PN} += "onekvm-extension-host (>= 0.1.0-r32) onekvm-core (>= 0.1.0-r115) onekvm-ui (>= 0.1.0-r67) onekvm-extension-dedicated-account"
OPKGBUILDCMD = "opkg-build -Z gzip"
do_install() {
    install -Dm0755 ${B}/target/${RUST_HOST_SYS}/${BUILD_DIR}/onekvm-extension-hid-macro ${D}${ONEKVM_EXTENSION_ROOT}/bin/onekvm-extension-hid-macro
    install -Dm0644 ${S}/web/scripts.js ${D}${ONEKVM_EXTENSION_ROOT}/web/scripts.js
    install -Dm0644 ${S}/web/scripts.js ${D}${ONEKVM_EXTENSION_ROOT}/web/page.js
    sed -e 's/@VERSION@/${PV}/g' -e 's/@ARCH@/${TARGET_ARCH}/g' ${S}/manifest.json.in > ${D}${ONEKVM_EXTENSION_ROOT}/manifest.json
}
