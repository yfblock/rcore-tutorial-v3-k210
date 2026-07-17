DOCKER_NAME ?= rcore-tutorial-v3
.PHONY: docker build_docker fmt
	
docker:
	docker run --rm -it -v ${PWD}:/mnt -w /mnt ${DOCKER_NAME} bash

build_docker: 
	docker build -t ${DOCKER_NAME} .

fmt:
	cargo fmt --manifest-path easy-fs/Cargo.toml
	cargo fmt --manifest-path easy-fs-fuse/Cargo.toml
	cargo fmt --manifest-path k210-sdcard/Cargo.toml
	cargo fmt --manifest-path os/Cargo.toml
	cargo fmt --manifest-path user/Cargo.toml
