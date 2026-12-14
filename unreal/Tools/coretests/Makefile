# Builds and runs the plain-C++ core tests with the same restrictions Unreal imposes (no exceptions, no RTTI).
# Run from the repo root:  make -C unreal/Tools/coretests test          (add FILTER=name to run a subset)
ROOT    := $(abspath ../../..)
SRC_DIR := $(ROOT)/unreal/Source/DasFluglotsen
CXX     ?= g++
CXXFLAGS := -std=c++17 -O1 -g -Wall -Wextra -Wno-unused-parameter -fno-exceptions -fno-rtti \
            -Wno-misleading-indentation -I$(SRC_DIR) -I$(SRC_DIR)/Dfl -I$(ROOT)/unreal/Tools/coretests -DDFL_DATA_DIR='"$(ROOT)/unreal/Content/Data"'
TEST_DIR := $(ROOT)/unreal/Tools/coretests/tests
SOURCES := $(shell find $(SRC_DIR)/Dfl $(TEST_DIR) -name '*.cpp' | sort)
HEADERS := $(shell find $(SRC_DIR)/Dfl $(TEST_DIR) -name '*.h')
BUILD   := $(ROOT)/target/coretests

test: $(BUILD)/dfl_tests
	$(BUILD)/dfl_tests $(FILTER)

$(BUILD)/dfl_tests: $(SOURCES) $(HEADERS)
	@mkdir -p $(BUILD)
	$(CXX) $(CXXFLAGS) $(SOURCES) -o $@
