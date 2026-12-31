#!/bin/sh
# Rents a Windows with a graphics chip of NVIDIA from AWS for about an hour, runs tour.ps1 there, brings the report here, and gives
# everything back.
#
#   windows/aws.sh quota                    whether the account may rent one, and how to ask for it
#   windows/aws.sh run [VERSION|SETUP.exe]  the tour through a release, or through an installer from here
#   windows/aws.sh clean                    gives back what is left, should `run` have been broken off
#
# It needs the `aws` program, signed in by the person whose account it is: this script never asks for keys. AWS_PROFILE says which
# one, AWS_REGION where, Frankfurt otherwise.
#
# What it costs: the computer by the second (g4dn.xlarge, below a dollar for an hour), its disk, and a few cents for the files.
# So that nobody pays for a forgotten one: it is gone as soon as it is switched off, and it does that itself after the tour, and
# two hours after its start whatever happens. Nobody can connect to it from outside.
set -eu
export AWS_PAGER="" AWS_REGION="${AWS_REGION:-eu-central-1}"
export AWS_DEFAULT_REGION="$AWS_REGION"
here=$(cd "$(dirname "$0")" && pwd)
name=app-tour kind=${KIND:-g4dn.xlarge}
QUOTA=L-DB2E81BA
say() { echo "$(date +%H:%M:%S) $*"; }

account() {
    command -v aws > /dev/null || { echo "the aws program is not here: https://aws.amazon.com/cli/" >&2; exit 1; }
    aws sts get-caller-identity --query Account --output text 2> /dev/null \
        || { echo "nobody is signed in to AWS here. The person with the account does that: aws login, or aws configure sso" >&2; exit 1; }
}

quota() {
    has=$(aws service-quotas get-service-quota --service-code ec2 --quota-code $QUOTA --query Quota.Value --output text)
    if [ "${has%.*}" -ge 4 ]; then
        say "the account may use ${has%.*} processors of such computers in $AWS_REGION. One needs 4"
        return
    fi
    asked=$(aws service-quotas list-requested-service-quota-change-history-by-quota --service-code ec2 --quota-code $QUOTA \
        --query 'sort_by(RequestedQuotas, &Created)[-1].Status' --output text)
    case $asked in
        PENDING | CASE_OPENED)
            echo "The account may not rent one yet. It has been asked for in $AWS_REGION, and AWS has not decided ($asked). Nothing to do but wait"
            return 1 ;;
        DENIED | NOT_APPROVED | CASE_CLOSED) echo "AWS has answered the last request with $asked. The mail from AWS says why" ;;
    esac
    echo "The account may not rent one yet: ${has%.*} of the 4 processors that it needs, in $AWS_REGION. This asks for it:"
    echo "  aws service-quotas request-service-quota-increase --region $AWS_REGION --service-code ec2 --quota-code $QUOTA --desired-value 4"
    return 1
}

# Everything has the same name, so that it can be found again.
clean() {
    ids=$(aws ec2 describe-instances --filters "Name=tag:Name,Values=$name" \
        "Name=instance-state-name,Values=pending,running,stopping,stopped" --query 'Reservations[].Instances[].InstanceId' --output text)
    if [ -n "$ids" ]; then
        # shellcheck disable=SC2086
        aws ec2 terminate-instances --instance-ids $ids > /dev/null
        say "the computer is given back: $ids"
        # shellcheck disable=SC2086
        aws ec2 wait instance-terminated --instance-ids $ids
    fi
    for g in $(aws ec2 describe-security-groups --filters "Name=group-name,Values=$name" --query 'SecurityGroups[].GroupId' --output text); do
        aws ec2 delete-security-group --group-id "$g" > /dev/null
    done
    if aws iam get-role --role-name $name > /dev/null 2>&1; then
        aws iam remove-role-from-instance-profile --instance-profile-name $name --role-name $name 2> /dev/null || true
        aws iam delete-instance-profile --instance-profile-name $name 2> /dev/null || true
        aws iam delete-role-policy --role-name $name --policy-name files 2> /dev/null || true
        aws iam delete-role --role-name $name
    fi
    bucket=$name-$1-$AWS_REGION
    if aws s3api head-bucket --bucket "$bucket" > /dev/null 2>&1; then
        aws s3 rb "s3://$bucket" --force > /dev/null
    fi
    say "nothing is left at AWS"
}

run() {
    what=${1:-0.2.1} setup=
    case $what in *.exe) [ -f "$what" ] || { echo "there is no $what" >&2; exit 1; }; setup=$what ;; esac
    me=$(account)
    quota
    clean "$me"
    bucket=$name-$me-$AWS_REGION
    out=$here/../target/tour-aws
    mkdir -p "$out"
    trap 'clean "$me"' EXIT
    trap 'exit 130' INT TERM

    if [ "$AWS_REGION" = us-east-1 ]; then
        aws s3api create-bucket --bucket "$bucket" > /dev/null
    else
        aws s3api create-bucket --bucket "$bucket" --create-bucket-configuration "LocationConstraint=$AWS_REGION" > /dev/null
    fi
    aws s3 cp --only-show-errors "$here/tour.ps1" "s3://$bucket/in/tour.ps1"
    [ -z "$setup" ] || aws s3 cp --only-show-errors "$setup" "s3://$bucket/in/setup.exe"

    # The computer may read and write there, and load the driver of NVIDIA that AWS has for its customers. Nothing else.
    aws iam create-role --role-name $name --assume-role-policy-document \
        '{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ec2.amazonaws.com"},"Action":"sts:AssumeRole"}]}' > /dev/null
    aws iam put-role-policy --role-name $name --policy-name files --policy-document '{"Version":"2012-10-17","Statement":[
        {"Effect":"Allow","Action":["s3:GetObject","s3:PutObject"],"Resource":"arn:aws:s3:::'"$bucket"'/*"},
        {"Effect":"Allow","Action":["s3:GetObject"],"Resource":"arn:aws:s3:::ec2-windows-nvidia-drivers/*"},
        {"Effect":"Allow","Action":["s3:ListBucket"],"Resource":["arn:aws:s3:::'"$bucket"'","arn:aws:s3:::ec2-windows-nvidia-drivers"]}]}'
    aws iam create-instance-profile --instance-profile-name $name > /dev/null
    aws iam add-role-to-instance-profile --instance-profile-name $name --role-name $name
    vpc=$(aws ec2 describe-vpcs --filters Name=is-default,Values=true --query 'Vpcs[0].VpcId' --output text)
    [ "$vpc" != None ] || { echo "the account has no default network in $AWS_REGION: aws ec2 create-default-vpc" >&2; exit 1; }
    # A new one lets nobody in.
    group=$(aws ec2 create-security-group --group-name $name --description "Nobody comes in" --vpc-id "$vpc" --query GroupId --output text)
    image=$(aws ssm get-parameter --name /aws/service/ami-windows-latest/Windows_Server-2022-English-Full-Base --query Parameter.Value --output text)

    begin=$(mktemp)
    { echo "<powershell>"; sed -e "s/@BUCKET@/$bucket/" -e "s/@REGION@/$AWS_REGION/" -e "s/@VERSION@/${what##*/}/" "$here/aws.ps1"; echo "</powershell>"; } > "$begin"
    # It takes a moment until the role is known everywhere, and not every part of a region has such computers.
    id=
    for try in 1 2 3 4; do
        for net in $(aws ec2 describe-subnets --filters "Name=vpc-id,Values=$vpc" Name=default-for-az,Values=true --query 'Subnets[].SubnetId' --output text); do
            id=$(aws ec2 run-instances --image-id "$image" --instance-type "$kind" --subnet-id "$net" --security-group-ids "$group" \
                --iam-instance-profile "Name=$name" --instance-initiated-shutdown-behavior terminate --user-data "file://$begin" \
                --metadata-options HttpTokens=required \
                --block-device-mappings 'DeviceName=/dev/sda1,Ebs={VolumeSize=60,VolumeType=gp3,DeleteOnTermination=true}' \
                --tag-specifications "ResourceType=instance,Tags=[{Key=Name,Value=$name}]" \
                --query 'Instances[0].InstanceId' --output text 2> "$out/refused.txt") && break 2
            id=
        done
        [ "$try" = 4 ] || sleep 15
    done
    rm -f "$begin"
    [ -n "$id" ] || { cat "$out/refused.txt" >&2; exit 1; }
    rm -f "$out/refused.txt"
    say "$id has started, a $kind. The driver and the tour take about 30 minutes"

    was=
    for _ in $(seq 240); do
        now=$(aws s3 cp "s3://$bucket/out/state.txt" - 2> /dev/null | tr -d '\r' || true)
        [ "$now" = "$was" ] || say "$now"
        was=$now
        case $now in done*) break ;; esac
        state=$(aws ec2 describe-instances --instance-ids "$id" --query 'Reservations[0].Instances[0].State.Name' --output text)
        case $state in pending | running) ;; *) say "the computer is $state"; break ;; esac
        sleep 15
    done
    aws s3 cp --only-show-errors --recursive "s3://$bucket/out" "$out"
    [ ! -f "$out/tour.zip" ] || unzip -qo "$out/tour.zip" -d "$out"
    [ -f "$out/report.md" ] || { echo "there is no report. What there is lies in $out" >&2; exit 1; }
    cat "$out/report.md"
    ! grep -q '^| failed' "$out/report.md"
}

case ${1:-} in
    quota) account > /dev/null; quota ;;
    run) shift; run "$@" ;;
    clean) me=$(account); clean "$me" ;;
    *) sed -n '2,8s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
