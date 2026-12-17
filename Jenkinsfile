// Pipeline Jenkins (multibranch) cho vietsoft-server: build ảnh, đẩy lên Azure Container Registry,
// triển khai lên máy ảo bằng deploy/deploy.sh (deploy/README.md).
//
//   dev      -> dev     (tự động)
//   releases  -> production  (cần người trong nhóm `releases-approvers` duyệt)
//   nhánh khác: không chạy gì (kiểm thử: .github/workflows/ci.yml (chỉ chạy nếu repo ở GitHub))
//
// Biến môi trường toàn cục của Jenkins (Manage Jenkins > System > Global properties):
//   VIETSOFT_DEV_VM_HOST    ví dụ vietsoft-vm-dev.malaysiawest.cloudapp.azure.com (không ghi azureuser@)
//   VIETSOFT_PROD_VM_HOST   tên máy ảo production (không ghi azureuser@)
//
// Credentials:
//   acr-credentials            Username with password của registry (agent đẩy ảnh, máy ảo kéo ảnh)
//   vietsoft-vm-dev-ssh-key    SSH Username with private key (azureuser) vào máy ảo dev
//   vietsoft-vm-prod-ssh-key   như trên, cho máy ảo production (khóa riêng)

pipeline {
    agent none

    environment {
        ACR_LOGIN_SERVER = "casanosregistry.azurecr.io"

        VIETSOFT_DEV_VM_HOST    = "azureuser@${env.VIETSOFT_DEV_VM_HOST ?: 'xxx.xxx.xx.x'}"
        VIETSOFT_PROD_VM_HOST   = "azureuser@${env.VIETSOFT_PROD_VM_HOST ?: 'xxx.xxx.xx.x'}"


        IMAGE_NAME = 'vietsoft-server'
        DEPLOY_DIR = '/workspace/vietsoft'
    }

    options {
        timestamps()
        disableConcurrentBuilds()
        skipDefaultCheckout(true)
        buildDiscarder(logRotator(numToKeepStr: '30'))
    }

    stages {
        stage('Build & Push') {
            when { anyOf { branch 'dev'; branch 'releases' } }
            agent any

            environment {
                // Username with password: ACR_CREDS_USR, ACR_CREDS_PSW.
                ACR_CREDS = credentials('acr-credentials')
            }

            stages {
                stage('Determine Environment') {
                    steps {
                        checkout scm
                        script {
                            if (env.BRANCH_NAME == 'dev') {
                                env.DEPLOY_ENV = 'dev'
                                env.VM_HOST = env.VIETSOFT_DEV_VM_HOST
                                env.VM_SSH_KEY = 'vietsoft-vm-dev-ssh-key'
                            } else {
                                env.DEPLOY_ENV = 'production'
                                env.VM_HOST = env.VIETSOFT_PROD_VM_HOST
                                env.VM_SSH_KEY = 'vietsoft-vm-prod-ssh-key'
                            }
                            if (!env.VM_HOST) {
                                error "Chưa đặt địa chỉ máy ảo cho ${env.DEPLOY_ENV}."
                            }

                            String appVersion = sh(
                                script: "sed -n 's/^version = \"\\(.*\\)\"/\\1/p' Cargo.toml | head -n 1",
                                returnStdout: true
                            ).trim()
                            String shortCommit = env.GIT_COMMIT ? env.GIT_COMMIT.take(7) : 'local'
                            env.VERSION = "${appVersion}-${env.BRANCH_NAME}-${env.BUILD_NUMBER}-${shortCommit}"
                            env.FULL_IMAGE = "${env.ACR_LOGIN_SERVER}/${env.IMAGE_NAME}:${env.VERSION}"

                            echo """\
                                Branch:      ${env.BRANCH_NAME}
                                Environment: ${env.DEPLOY_ENV}
                                Image:       ${env.FULL_IMAGE}
                                VM:          ${env.VM_HOST}""".stripIndent()
                        }
                    }
                }

                stage('Build Image') {
                    steps {
                        // BuildKit cần cho cache mount trong Dockerfile (registry, target của Cargo).
                        sh '''
                            set -e
                            docker buildx build \
                                --load \
                                -f services/feco-server/Dockerfile \
                                --label org.opencontainers.image.revision="$GIT_COMMIT" \
                                --label org.opencontainers.image.version="$VERSION" \
                                -t "$FULL_IMAGE" \
                                .
                        '''
                    }
                }

                stage('Push to ACR') {
                    steps {
                        sh '''
                            set -e
                            printf '%s' "$ACR_CREDS_PSW" | docker login "$ACR_LOGIN_SERVER" \
                                -u "$ACR_CREDS_USR" --password-stdin
                            docker push "$FULL_IMAGE"
                        '''
                    }
                }
            }

            post {
                always {
                    sh '''
                        docker logout "$ACR_LOGIN_SERVER" >/dev/null 2>&1 || true
                        if [ -n "$FULL_IMAGE" ]; then docker rmi "$FULL_IMAGE" >/dev/null 2>&1 || true; fi
                    '''
                }
            }
        }

        // Không giữ executor trong lúc chờ duyệt: ảnh đã nằm trên ACR.
        stage('Approve Production Deployment') {
            when { branch 'releases' }
            agent none
            steps {
                timeout(time: 24, unit: 'HOURS') {
                    input(
                        message: """\
                            Deploy to PRODUCTION?

                            Commit: ${env.GIT_COMMIT}
                            Image:  ${env.FULL_IMAGE}
                            VM:     ${env.VM_HOST}""".stripIndent(),
                        ok: 'Deploy',
                        submitter: 'releases-approvers'
                    )
                }
            }
        }

        stage('Deploy to VM') {
            when { anyOf { branch 'dev'; branch 'releases' } }
            agent any

            environment {
                // Máy ảo kéo ảnh bằng cùng tài khoản registry.
                ACR_CREDS = credentials('acr-credentials')
            }

            steps {
                // Cùng commit với lúc build (multibranch giữ nguyên revision).
                checkout scm
                sshagent(credentials: [env.VM_SSH_KEY]) {
                        sh '''
                            set -e
                            # Lần đầu tự ghi nhận khóa của máy ảo vào ~/.ssh/known_hosts của agent; các lần
                            # sau khóa đổi thì ssh từ chối (chống giả mạo máy ảo).
                            SSH="ssh -o BatchMode=yes -o StrictHostKeyChecking=accept-new $VM_HOST"

                            echo "Deploying $FULL_IMAGE to $DEPLOY_ENV ($VM_HOST:$DEPLOY_DIR)"

                            # Secret đi qua stdin, không nằm trên dòng lệnh hay trong nhật ký của máy ảo.
                            printf '%s' "$ACR_CREDS_PSW" | $SSH \
                                "docker login '$ACR_LOGIN_SERVER' -u '$ACR_CREDS_USR' --password-stdin"

                            # Giữ bản cấu hình hiện tại để deploy.sh biết dịch vụ nào cần tạo lại.
                            $SSH "set -e; mkdir -p '$DEPLOY_DIR'; cd '$DEPLOY_DIR';
                                  rm -rf .previous; mkdir -p .previous/deploy .previous/infra;
                                  for d in kratos hydra clamav caddy; do
                                      [ -d deploy/\\$d ] && cp -a deploy/\\$d .previous/deploy/ || true;
                                  done;
                                  [ -d infra/kratos ] && cp -a infra/kratos .previous/infra/ || true"

                            # Chỉ tệp đã commit: .env và secrets/ trên máy ảo giữ nguyên.
                            tar -czf - deploy infra/kratos | $SSH "tar -xzf - -C '$DEPLOY_DIR'"

                            $SSH "bash '$DEPLOY_DIR/deploy/deploy.sh' '$FULL_IMAGE' '$DEPLOY_DIR/.previous'"
                        '''
                }
            }
        }
    }

    post {
        success {
            echo "Deployed ${env.FULL_IMAGE} to ${env.DEPLOY_ENV} (${env.VM_HOST})."
        }
        failure {
            echo 'Pipeline failed - check the logs above.'
        }
        aborted {
            echo 'Production deployment was aborted or approval timed out.'
        }
    }
}
