//! EC2 (Query API, XML answers): the network a sandbox runs on. Setup picks subnets whose route table sends the
//! internet through an internet gateway (a task with a public IP on any other can't pull its image or be reached:
//! `aws_bootstrap_refuses_subnet_without_igw_route`) and makes [`SECURITY_GROUP`]. Each create opens [`PORT`] to this
//! computer's public address only, and closes the address it had before.

use crate::{Call, PORT, SECURITY_GROUP, endpoint, xml};

const VERSION: &str = "2016-11-15";

fn call(region: &str, action: &str, params: &[(String, String)]) -> Call {
    Call::query("ec2", region, endpoint("ec2", region), action, VERSION, params)
}

fn p(k: impl Into<String>, v: impl Into<String>) -> (String, String) {
    (k.into(), v.into())
}

fn filters(fs: &[(&str, &str)]) -> Vec<(String, String)> {
    fs.iter()
        .enumerate()
        .flat_map(|(i, (n, v))| [p(format!("Filter.{}.Name", i + 1), *n), p(format!("Filter.{}.Value.1", i + 1), *v)])
        .collect()
}

pub fn default_vpc(region: &str) -> Call {
    call(region, "DescribeVpcs", &filters(&[("is-default", "true")]))
}

pub fn parse_vpc(body: &str) -> Option<String> {
    xml::parse(body)?.items("vpcSet").into_iter().find_map(|i| i.text_of("vpcId").map(str::to_owned))
}

/// The default VPC's default subnets (one per zone).
pub fn default_subnets(region: &str, vpc: &str) -> Call {
    call(region, "DescribeSubnets", &filters(&[("vpc-id", vpc), ("default-for-az", "true")]))
}

/// The subnets a destination names (`subnets`), to learn their VPC.
pub fn subnets_by_id(region: &str, ids: &[String]) -> Call {
    let ps: Vec<_> = ids.iter().enumerate().map(|(i, s)| p(format!("SubnetId.{}", i + 1), s.as_str())).collect();
    call(region, "DescribeSubnets", &ps)
}

/// `(subnet, vpc)` for each subnet in a `DescribeSubnets` answer.
pub fn parse_subnets(body: &str) -> Vec<(String, String)> {
    xml::parse(body)
        .map(|x| {
            x.items("subnetSet")
                .into_iter()
                .filter_map(|i| Some((i.text_of("subnetId")?.to_owned(), i.text_of("vpcId").unwrap_or_default().to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn route_tables(region: &str, vpc: &str) -> Call {
    call(region, "DescribeRouteTables", &filters(&[("vpc-id", vpc)]))
}

/// One route table: whether it's its VPC's main one, the subnets tied to it, and whether it sends `0.0.0.0/0` to an
/// internet gateway.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RouteTable {
    pub main: bool,
    pub subnets: Vec<String>,
    pub internet: bool,
}

pub fn parse_route_tables(body: &str) -> Vec<RouteTable> {
    let Some(x) = xml::parse(body) else { return Vec::new() };
    x.items("routeTableSet")
        .into_iter()
        .map(|t| {
            let assoc = t.child("associationSet").map(|a| a.children.iter().collect::<Vec<_>>()).unwrap_or_default();
            let routes = t.child("routeSet").map(|a| a.children.iter().collect::<Vec<_>>()).unwrap_or_default();
            RouteTable {
                main: assoc.iter().any(|a| a.text_of("main") == Some("true")),
                subnets: assoc.iter().filter_map(|a| a.text_of("subnetId").map(str::to_owned)).collect(),
                internet: routes.iter().any(|r| {
                    r.text_of("destinationCidrBlock") == Some("0.0.0.0/0")
                        && r.text_of("gatewayId").is_some_and(|g| g.starts_with("igw-"))
                        && r.text_of("state") != Some("blackhole")
                }),
            }
        })
        .collect()
}

/// Which of `subnets` reach the internet through a gateway (by their own route table, else the VPC's main one):
/// `(kept, refused)`.
pub fn internet_subnets(subnets: &[String], tables: &[RouteTable]) -> (Vec<String>, Vec<String>) {
    let main = tables.iter().find(|t| t.main);
    subnets.iter().cloned().partition(|s| tables.iter().find(|t| t.subnets.contains(s)).or(main).is_some_and(|t| t.internet))
}

pub fn find_security_group(region: &str, vpc: &str) -> Call {
    call(region, "DescribeSecurityGroups", &filters(&[("group-name", SECURITY_GROUP), ("vpc-id", vpc)]))
}

pub fn parse_security_group(body: &str) -> Option<String> {
    xml::parse(body)?.items("securityGroupInfo").into_iter().find_map(|i| i.text_of("groupId").map(str::to_owned))
}

/// `CreateSecurityGroup` [`SECURITY_GROUP`] in `vpc`: no ingress until a create opens the port to this computer.
pub fn create_security_group(region: &str, vpc: &str) -> Call {
    call(
        region,
        "CreateSecurityGroup",
        &[
            p("GroupName", SECURITY_GROUP),
            p("GroupDescription", "wisp sandboxes: the wisp port, open to the computers that made them"),
            p("VpcId", vpc),
            p("TagSpecification.1.ResourceType", "security-group"),
            p("TagSpecification.1.Tag.1.Key", "wisp-managed"),
            p("TagSpecification.1.Tag.1.Value", "true"),
        ],
    )
}

/// `CreateSecurityGroup`'s answer.
pub fn parse_group_id(body: &str) -> Option<String> {
    xml::parse(body)?.find("groupId").map(str::to_owned)
}

/// The rule's description: whose computer it opens the port to (only EC2's allowed characters).
pub fn rule_tag(host: &str) -> String {
    let h: String = host.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).take(200).collect();
    format!("wisp-host={h}")
}

/// Opens [`PORT`] to `cidr` (this computer's `/32`); a rule already there is `InvalidPermission.Duplicate`.
pub fn authorize(region: &str, group: &str, cidr: &str, host: &str) -> Call {
    call(
        region,
        "AuthorizeSecurityGroupIngress",
        &[
            p("GroupId", group),
            p("IpPermissions.1.IpProtocol", "tcp"),
            p("IpPermissions.1.FromPort", PORT.to_string()),
            p("IpPermissions.1.ToPort", PORT.to_string()),
            p("IpPermissions.1.IpRanges.1.CidrIp", cidr),
            p("IpPermissions.1.IpRanges.1.Description", rule_tag(host)),
        ],
    )
}

pub fn group_rules(region: &str, group: &str) -> Call {
    call(region, "DescribeSecurityGroupRules", &filters(&[("group-id", group)]))
}

/// The ingress rules this computer opened before for another address (its address changed): their ids.
pub fn stale_rules(body: &str, host: &str, cidr: &str) -> Vec<String> {
    let tag = rule_tag(host);
    let Some(x) = xml::parse(body) else { return Vec::new() };
    x.items("securityGroupRuleSet")
        .into_iter()
        .filter(|r| r.text_of("isEgress") == Some("false") && r.text_of("description") == Some(tag.as_str()))
        .filter(|r| r.text_of("cidrIpv4") != Some(cidr))
        .filter_map(|r| r.text_of("securityGroupRuleId").map(str::to_owned))
        .collect()
}

pub fn revoke(region: &str, group: &str, rules: &[String]) -> Call {
    let mut ps = vec![p("GroupId", group)];
    ps.extend(rules.iter().enumerate().map(|(i, r)| p(format!("SecurityGroupRuleId.{}", i + 1), r.as_str())));
    call(region, "RevokeSecurityGroupIngress", &ps)
}

pub fn delete_security_group(region: &str, group: &str) -> Call {
    call(region, "DeleteSecurityGroup", &[p("GroupId", group)])
}

pub fn network_interface(region: &str, eni: &str) -> Call {
    call(region, "DescribeNetworkInterfaces", &[p("NetworkInterfaceId.1", eni)])
}

/// The interface's public IPv4, once it has one.
pub fn parse_public_ip(body: &str) -> Option<core::net::Ipv4Addr> {
    xml::parse(body)?.find("publicIp")?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLES: &str = r"<DescribeRouteTablesResponse><routeTableSet>
<item><routeTableId>rtb-main</routeTableId><routeSet>
  <item><destinationCidrBlock>172.31.0.0/16</destinationCidrBlock><gatewayId>local</gatewayId><state>active</state></item>
  <item><destinationCidrBlock>0.0.0.0/0</destinationCidrBlock><gatewayId>igw-1</gatewayId><state>active</state></item>
</routeSet><associationSet><item><main>true</main></item></associationSet></item>
<item><routeTableId>rtb-private</routeTableId><routeSet>
  <item><destinationCidrBlock>0.0.0.0/0</destinationCidrBlock><natGatewayId>nat-1</natGatewayId><state>active</state></item>
</routeSet><associationSet><item><subnetId>subnet-private</subnetId><main>false</main></item></associationSet></item>
<item><routeTableId>rtb-dead</routeTableId><routeSet>
  <item><destinationCidrBlock>0.0.0.0/0</destinationCidrBlock><gatewayId>igw-gone</gatewayId><state>blackhole</state></item>
</routeSet><associationSet><item><subnetId>subnet-dead</subnetId></item></associationSet></item>
</routeTableSet></DescribeRouteTablesResponse>";

    /// ADR-0192 edge case: a task with a public IP in a subnet with no internet gateway route never comes up.
    #[test]
    fn aws_bootstrap_refuses_subnet_without_igw_route() {
        let t = parse_route_tables(TABLES);
        assert_eq!(t.len(), 3);
        let subnets = ["subnet-a".to_owned(), "subnet-private".to_owned(), "subnet-dead".to_owned()];
        let (kept, refused) = internet_subnets(&subnets, &t);
        assert_eq!(kept, ["subnet-a"], "an unassociated subnet uses the main table, which has the gateway");
        assert_eq!(refused, ["subnet-private", "subnet-dead"], "a NAT-only or blackholed route isn't a way in");
        assert_eq!(internet_subnets(&subnets, &[]).0, Vec::<String>::new(), "no table at all: nothing passes");
    }

    #[test]
    fn the_port_opens_to_this_computer_and_its_old_address_closes() {
        let a = authorize("us-east-1", "sg-1", "203.0.113.9/32", "peer:abc 1");
        let body = String::from_utf8(a.body).unwrap();
        assert!(body.contains("IpPermissions.1.FromPort=4477") && body.contains("CidrIp=203.0.113.9%2F32"), "{body}");
        assert!(body.contains("Description=wisp-host%3Dpeerabc1"), "only EC2's characters: {body}");
        let rules = r"<DescribeSecurityGroupRulesResponse><securityGroupRuleSet>
<item><securityGroupRuleId>sgr-old</securityGroupRuleId><isEgress>false</isEgress><cidrIpv4>198.51.100.1/32</cidrIpv4><description>wisp-host=peerabc1</description></item>
<item><securityGroupRuleId>sgr-now</securityGroupRuleId><isEgress>false</isEgress><cidrIpv4>203.0.113.9/32</cidrIpv4><description>wisp-host=peerabc1</description></item>
<item><securityGroupRuleId>sgr-other</securityGroupRuleId><isEgress>false</isEgress><cidrIpv4>192.0.2.1/32</cidrIpv4><description>wisp-host=someoneelse</description></item>
<item><securityGroupRuleId>sgr-out</securityGroupRuleId><isEgress>true</isEgress><cidrIpv4>0.0.0.0/0</cidrIpv4></item>
</securityGroupRuleSet></DescribeSecurityGroupRulesResponse>";
        assert_eq!(stale_rules(rules, "peer:abc 1", "203.0.113.9/32"), ["sgr-old"], "another computer's rule stays");
        let r = String::from_utf8(revoke("us-east-1", "sg-1", &["sgr-old".into()]).body).unwrap();
        assert!(r.ends_with("GroupId=sg-1&SecurityGroupRuleId.1=sgr-old"), "{r}");
    }

    #[test]
    fn vpcs_subnets_groups_and_addresses_parse() {
        assert_eq!(parse_vpc("<r><vpcSet><item><vpcId>vpc-9</vpcId></item></vpcSet></r>").as_deref(), Some("vpc-9"));
        assert_eq!(parse_vpc("<r><vpcSet/></r>"), None);
        let s = "<r><subnetSet><item><subnetId>subnet-1</subnetId><vpcId>vpc-9</vpcId></item><item><subnetId>subnet-2</subnetId><vpcId>vpc-9</vpcId></item></subnetSet></r>";
        assert_eq!(parse_subnets(s), [("subnet-1".into(), "vpc-9".into()), ("subnet-2".into(), "vpc-9".into())]);
        let g = "<r><securityGroupInfo><item><groupId>sg-7</groupId><groupName>wisp-sandbox-sg</groupName></item></securityGroupInfo></r>";
        assert_eq!(parse_security_group(g).as_deref(), Some("sg-7"));
        assert_eq!(
            parse_group_id("<CreateSecurityGroupResponse><groupId>sg-8</groupId></CreateSecurityGroupResponse>").as_deref(),
            Some("sg-8")
        );
        let eni = "<r><networkInterfaceSet><item><association><publicIp>54.1.2.3</publicIp></association><privateIpAddress>172.31.1.1</privateIpAddress></item></networkInterfaceSet></r>";
        assert_eq!(parse_public_ip(eni), Some("54.1.2.3".parse().unwrap()));
        assert_eq!(parse_public_ip("<r><networkInterfaceSet><item/></networkInterfaceSet></r>"), None);
    }
}
