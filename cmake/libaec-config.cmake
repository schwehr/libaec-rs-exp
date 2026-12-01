# libaec-config.cmake
# -------------------
#
# Finds the AEC library (libaec-rs drop-in C ABI).
#
# Static vs. shared
# -----------------
# Set libaec_USE_STATIC_LIBS to ON before calling find_package(libaec CONFIG)
# to select static targets.
#
# Components
# ----------
# Recognized components are "shared" and "static".

set(libaec_VERSION "1.1.8")

include(${CMAKE_CURRENT_LIST_DIR}/libaec_shared-targets.cmake OPTIONAL)
include(${CMAKE_CURRENT_LIST_DIR}/libaec_static-targets.cmake OPTIONAL)

foreach(_flavor shared static)
  if(TARGET libaec::aec-${_flavor} AND TARGET libaec::sz-${_flavor})
    set(${CMAKE_FIND_PACKAGE_NAME}_${_flavor}_FOUND TRUE)
  else()
    set(${CMAKE_FIND_PACKAGE_NAME}_${_flavor}_FOUND FALSE)
  endif()
endforeach()
unset(_flavor)

foreach(_comp IN LISTS ${CMAKE_FIND_PACKAGE_NAME}_FIND_COMPONENTS)
  if(NOT ${CMAKE_FIND_PACKAGE_NAME}_${_comp}_FOUND
      AND ${CMAKE_FIND_PACKAGE_NAME}_FIND_REQUIRED_${_comp})
    string(APPEND ${CMAKE_FIND_PACKAGE_NAME}_NOT_FOUND_MESSAGE
      "Required component ${_comp} not found. ")
    set(${CMAKE_FIND_PACKAGE_NAME}_FOUND FALSE)
  endif()
endforeach()
unset(_comp)

if(libaec_USE_STATIC_LIBS)
  set(_libaec_flavor static)
else()
  set(_libaec_flavor shared)
endif()

if(${CMAKE_FIND_PACKAGE_NAME}_${_libaec_flavor}_FOUND)
  if(NOT TARGET libaec::aec AND NOT TARGET libaec::sz)
    add_library(libaec::aec ALIAS libaec::aec-${_libaec_flavor})
    add_library(libaec::sz ALIAS libaec::sz-${_libaec_flavor})
  endif()
else()
  string(TOUPPER ${_libaec_flavor} _libaec_flavor_uc)
  string(APPEND ${CMAKE_FIND_PACKAGE_NAME}_NOT_FOUND_MESSAGE
    "${_libaec_flavor_uc} versions of libaec::aec and libaec::sz not found.")
  set(${CMAKE_FIND_PACKAGE_NAME}_FOUND FALSE)
  unset(_libaec_flavor_uc)
endif()
unset(_libaec_flavor)

if(TARGET libaec::sz)
  get_target_property(SZIP_INCLUDE_DIR
    libaec::sz INTERFACE_INCLUDE_DIRECTORIES)
  if(SZIP_INCLUDE_DIR)
    list(GET SZIP_INCLUDE_DIR 0 SZIP_INCLUDE_DIR)
  endif()

  get_property(_isMultiConfig GLOBAL PROPERTY GENERATOR_IS_MULTI_CONFIG)
  if(_isMultiConfig)
    string(TOUPPER "${CMAKE_CONFIGURATION_TYPES}" _build_types)
  else()
    string(TOUPPER "${CMAKE_BUILD_TYPE}" _build_types)
  endif()
  get_target_property(_imported_configs libaec::sz IMPORTED_CONFIGURATIONS)
  list(APPEND _build_types ${_imported_configs})
  list(REMOVE_DUPLICATES _build_types)

  foreach(_config ${_build_types})
    get_target_property(_library_chk
      libaec::sz "IMPORTED_IMPLIB_${_config}")
    if(EXISTS "${_library_chk}")
      set(SZIP_LIBRARIES "${_library_chk}")
      break()
    else()
      get_target_property(_lib_check
        libaec::sz "IMPORTED_LOCATION_${_config}")
      if(EXISTS "${_lib_check}")
        set(SZIP_LIBRARIES "${_lib_check}")
        break()
      endif()
    endif()
  endforeach()

  set(SZIP_VERSION "2.0.1")
  set(SZIP_FOUND "TRUE")
endif()
