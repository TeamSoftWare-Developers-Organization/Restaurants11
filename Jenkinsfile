pipeline {
    agent any

    options {
        disableConcurrentBuilds()
        timestamps()
    }

    stages {
        stage('1. Secret Scanning (Gitleaks CLI)') {
            steps {
                sh 'gitleaks detect --source . --no-git --redact --exit-code 1'
            }
        }

        stage('2. SAST Scan (Semgrep CE)') {
            steps {
                sh 'semgrep --config p/default --config p/owasp-top-ten --error --exclude node_modules --exclude target --exclude .next .'
            }
        }

        stage('3. Rust Supply Chain (cargo-audit & cargo-deny)') {
            steps {
                dir('restaurant-frontend/src-tauri') {
                    sh '''
                        cargo audit --deny warnings
                        cargo deny check advisories licenses sources
                    '''
                }
            }
        }

        stage('4. Filesystem & Dependency CVEs (Trivy)') {
            steps {
                sh 'trivy fs --exit-code 1 --severity CRITICAL,HIGH --skip-dirs node_modules,target,.next .'
            }
        }
    }

    post {
        failure {
            echo 'SECURITY GATE FAILED: Build halted due to leaked secret, SAST finding, or CRITICAL/HIGH CVE.'
        }
    }
}
